//! Isolate response encoding from PostgreSQL, query compilation and client
//! decoding. Run in Release. With --tls, use the ephemeral lab PFX and CA,
//! and write over a bounded, in-memory TLS 1.2 connection.
use posql_core::{Column, Kind, Value};
use posql_tds::ResponseWriter;
use std::{env, fs, hint::black_box, time::Instant};
use tokio::io::{AsyncReadExt, AsyncWrite, duplex};
use tokio_native_tls::{TlsAcceptor, TlsConnector, native_tls};

fn columns() -> [Column; 2] {
    [
        Column {
            name: "Id".into(),
            kind: Kind::Int,
            nullable: false,
        },
        Column {
            name: "Name".into(),
            kind: Kind::NVarChar,
            nullable: true,
        },
    ]
}

async fn emit(output: &mut (impl AsyncWrite + Unpin), columns: &[Column], rows: &[[Value; 2]]) {
    let mut writer = ResponseWriter::new(output, false);
    writer.start(columns).await.unwrap();
    for row in rows {
        writer.row(columns, black_box(row)).await.unwrap();
    }
    writer.finish(rows.len()).await.unwrap();
}

async fn tls_pair() -> (impl AsyncWrite + Unpin, impl tokio::io::AsyncRead + Unpin) {
    use native_tls::{Certificate, Identity, Protocol};
    let identity = Identity::from_pkcs12(
        &fs::read(env::var("POSQL_PFX").unwrap()).unwrap(),
        &env::var("POSQL_PFX_PASSWORD").unwrap(),
    )
    .unwrap();
    let server = TlsAcceptor::from(
        native_tls::TlsAcceptor::builder(identity)
            .min_protocol_version(Some(Protocol::Tlsv12))
            .max_protocol_version(Some(Protocol::Tlsv12))
            .build()
            .unwrap(),
    );
    let pem = fs::read(env::var("SSL_CERT_FILE").unwrap()).unwrap();
    let client = TlsConnector::from(
        native_tls::TlsConnector::builder()
            .disable_built_in_roots(true)
            .add_root_certificate(Certificate::from_pem(&pem).unwrap())
            .build()
            .unwrap(),
    );
    let (a, b) = duplex(4096);
    let (writer, reader) = tokio::join!(server.accept(a), client.connect("localhost", b));
    (writer.unwrap(), reader.unwrap())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let columns = columns();
    let rows: Vec<_> = (1..=1000)
        .map(|id| {
            [
                Value::Int(id),
                match id {
                    1 => Value::Null,
                    2 => Value::Text("Huế".into()),
                    3 => Value::Text("Đà Nẵng".into()),
                    _ => Value::Text(format!("customer-{id}")),
                },
            ]
        })
        .collect();
    let mut tls = if env::args().nth(1).as_deref() == Some("--tls") {
        Some(tls_pair().await)
    } else {
        None
    };
    let mode = if tls.is_some() { "tls" } else { "memory" };
    for n in [0, 1, 16, 256, 1000] {
        let input = &rows[..n];
        let mut wire = Vec::new();
        emit(&mut wire, &columns, input).await;
        let bytes = wire.len();
        let mut received = vec![0; bytes];
        let reps = if tls.is_some() {
            8192 / (n + 1) + 32
        } else {
            250_000 / (n + 1)
        };
        let mut samples = vec![];
        for round in 0..8 {
            let begin = Instant::now();
            for _ in 0..reps {
                if let Some((writer, reader)) = &mut tls {
                    let (_, read) = tokio::join!(
                        emit(writer, &columns, input),
                        reader.read_exact(&mut received)
                    );
                    assert_eq!(read.unwrap(), bytes);
                    assert_eq!(received, wire);
                } else {
                    wire.clear();
                    emit(&mut wire, &columns, input).await;
                    assert_eq!(black_box(&wire).len(), bytes);
                }
            }
            if round > 0 {
                samples.push(begin.elapsed().as_nanos() / reps as u128);
            }
        }
        samples.sort_unstable();
        println!(
            "mode={mode} rows={n} bytes={bytes} reps={reps} median_ns={} samples_ns={samples:?}",
            samples[3]
        );
    }
}
