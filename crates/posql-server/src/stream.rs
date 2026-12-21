//! One active query per TDS session. The PostgreSQL future is polled here,
//! not detached, so every exit path also drops the pending reader/transaction.
use posql_core::QueryPlan;
use posql_postgres::Session;
use posql_tds::{self as tds, ResponseWriter};
use std::{io, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite},
    sync::mpsc,
    time::timeout,
};
use tokio_postgres::NoTls;

const ROW_WINDOW: usize = 8;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(10);
const CANCEL_TIMEOUT: Duration = Duration::from_secs(1);
pub const ATTENTION: u8 = 6;

enum Outcome {
    Complete(usize),
    Failed(&'static str),
    Cancelled,
}

async fn pump(
    input: &mut (impl AsyncBufRead + Unpin),
    response: &mut ResponseWriter<impl AsyncWrite + Unpin>,
    pg: &mut Session,
    plan: &QueryPlan,
) -> io::Result<Outcome> {
    let (send, mut rows) = mpsc::channel(ROW_WINDOW);
    let execute = pg.execute(plan, send);
    tokio::pin!(execute);
    let mut completed = None;
    let mut started = false;
    loop {
        // A single poll of execute may enqueue several rows AND return.
        // Drain them in order even when the last event was an error.
        if rows.is_empty()
            && let Some(result) = completed
        {
            if !started && matches!(result, Outcome::Complete(0)) {
                response.start(&plan.columns).await?;
            }
            return Ok(result);
        }
        tokio::select! {
            biased;
            // Only peek in select!: dropping a partially read TDS header
            // would leave the session misaligned. Never cancel a packet write.
            incoming = input.fill_buf() => {
                if incoming?.is_empty() {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                let (kind, body) = timeout(CANCEL_TIMEOUT, tds::receive(input)).await??;
                if kind == ATTENTION && body.is_empty() {
                    return Ok(Outcome::Cancelled);
                }
                return Err(io::Error::new(io::ErrorKind::InvalidData,"pipelining is disabled"));
            }
            Some(row) = rows.recv() => {
                if !started {
                    response.start(&plan.columns).await?;
                    started=true;
                }
                response.row(&plan.columns, &row).await?;
            }
            result = &mut execute, if completed.is_none() => {
                completed = Some(match result {
                    Ok(n) => Outcome::Complete(n),
                    Err(reason) => Outcome::Failed(reason),
                });
            }
        }
    }
}

pub enum Next {
    Read,
    Close,
}

pub async fn run(
    input: &mut (impl AsyncBufRead + Unpin),
    output: &mut (impl AsyncWrite + Unpin),
    pg: &mut Session,
    plan: &QueryPlan,
    rpc: bool,
    id: u64,
    request: u64,
) -> io::Result<Next> {
    let mut response = ResponseWriter::new(output, rpc);
    let result = timeout(RESPONSE_TIMEOUT, pump(input, &mut response, pg, plan))
        .await
        .map_err(io::Error::from)
        .and_then(|r| r);
    match result {
        Ok(Outcome::Complete(count)) => {
            timeout(RESPONSE_TIMEOUT, response.finish(count)).await??;
            eprintln!("session={id} request={request} pg=ok rpc={rpc} rows={count}");
            return Ok(Next::Read);
        }
        Ok(Outcome::Failed(reason)) => {
            eprintln!("session={id} request={request} pg=error reason={reason}");
            timeout(RESPONSE_TIMEOUT, response.fail(50002)).await??;
        }
        cancelled_or_disconnected => {
            // A cancellation can race query completion. Never send another
            // statement on this connection even if PG accepted the signal.
            let token = pg.cancel_token();
            let sent = matches!(
                timeout(CANCEL_TIMEOUT, token.cancel_query(NoTls)).await,
                Ok(Ok(()))
            );
            eprintln!("session={id} request={request} pg_cancel_sent={sent}");
            cancelled_or_disconnected?;
            timeout(RESPONSE_TIMEOUT, response.attention()).await??;
        }
    }
    Ok(Next::Close)
}
