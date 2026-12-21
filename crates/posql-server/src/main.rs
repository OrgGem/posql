//! Local-only PoSQL proof of concept. The listener and PG backend
//! intentionally use loopback. Never supply production credentials here.
mod stream;
use posql_postgres::Session;
use posql_tds as tds;
use std::{env, fs, io, net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};
use tokio_native_tls::{
    TlsAcceptor,
    native_tls::{self, Identity, Protocol},
};
use tokio_postgres::Config;

struct Gateway {
    auth: tds::Login,
    tls: TlsAcceptor,
    pg: Config,
}

fn required(name: &str) -> io::Result<String> {
    env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| io::Error::other(format!("missing {name}")))
}

fn port(name: &str, default: u16) -> io::Result<u16> {
    env::var(name).map_or(Ok(default), |v| {
        v.parse()
            .map_err(|_| io::Error::other(format!("invalid {name}")))
    })
}

impl Gateway {
    fn load() -> io::Result<Self> {
        let pfx = fs::read(required("POSQL_PFX")?)?;
        let id = Identity::from_pkcs12(&pfx, &required("POSQL_PFX_PASSWORD")?)
            .map_err(|_| io::Error::other("cannot open PKCS#12 server identity"))?;
        let tls = native_tls::TlsAcceptor::builder(id)
            .min_protocol_version(Some(Protocol::Tlsv12))
            .max_protocol_version(Some(Protocol::Tlsv12))
            .build()
            .map_err(|_| io::Error::other("cannot configure TLS 1.2"))?;
        let mut pg = Config::new();
        pg.host("127.0.0.1")
            .port(port("PGPORT", 5432)?)
            .application_name("posql-poc")
            .dbname(&required("PGDATABASE")?)
            .user(&required("PGUSER")?)
            .password(required("PGPASSWORD")?)
            .connect_timeout(Duration::from_secs(4));
        Ok(Self {
            auth: tds::Login::new(&required("POSQL_USER")?, &required("POSQL_PASSWORD")?),
            tls: tls.into(),
            pg,
        })
    }

    async fn serve(&self, socket: TcpStream, id: u64) -> io::Result<()> {
        socket.set_nodelay(true)?;
        let (stream, mut pg) = timeout(Duration::from_secs(10), async {
            let mut stream = tds::handshake(socket, &self.tls).await?;
            let (kind, login) = tds::receive(&mut stream).await?;
            if kind != 0x10 || !self.auth.accepts(&login) {
                tds::send(&mut stream, &tds::error(18456, false)).await?;
                return Err(io::Error::other("login denied"));
            }
            drop(login);
            let pg = match Session::connect(&self.pg).await {
                Ok(pg) => pg,
                Err(reason) => {
                    tds::send(&mut stream, &tds::error(50002, false)).await?;
                    return Err(io::Error::other(reason));
                }
            };
            tds::send(&mut stream, &tds::login_ack()).await?;
            Ok((stream, pg))
        })
        .await??;

        let (reader, mut output) = tokio::io::split(stream);
        let mut input = tokio::io::BufReader::new(reader);
        let write_timeout = Duration::from_secs(10);
        for request in 1_u64.. {
            let (kind, packet) =
                timeout(Duration::from_secs(60), tds::receive(&mut input)).await??;
            if kind == stream::ATTENTION && packet.is_empty() {
                // Late arrival after the previous DONE. No active PG command.
                timeout(
                    write_timeout,
                    tds::ResponseWriter::new(&mut output, false).attention(),
                )
                .await??;
                break;
            }
            if !matches!(kind, 1 | 3) {
                timeout(
                    write_timeout,
                    tds::send(&mut output, &tds::error(50001, false)),
                )
                .await??;
                break;
            }
            let plan =
                tds::decode(kind, &packet).and_then(|q| posql_compiler::compile(&q.sql, &q.params));
            match plan {
                Err(reason) => {
                    eprintln!("session={id} request={request} rejected={reason}");
                    timeout(
                        write_timeout,
                        tds::send(&mut output, &tds::error(50001, kind == 3)),
                    )
                    .await??;
                }
                Ok(plan) => {
                    if let stream::Next::Close = stream::run(
                        &mut input,
                        &mut output,
                        &mut pg,
                        &plan,
                        kind == 3,
                        id,
                        request,
                    )
                    .await?
                    {
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let gateway = Arc::new(Gateway::load()?);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port("POSQL_PORT", 1433)?)).await?;
    println!("PoSQL listening on {}", listener.local_addr()?);
    let slots = Arc::new(Semaphore::new(16));
    for id in 1_u64.. {
        let (socket, _) = listener.accept().await?;
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let service = gateway.clone();
        tokio::spawn(async move {
            let _guard = permit;
            if let Err(err) = service.serve(socket, id).await
                && err.kind() != io::ErrorKind::UnexpectedEof
            {
                eprintln!("session={id} ended: {err}");
            }
        });
    }
    Ok(())
}
