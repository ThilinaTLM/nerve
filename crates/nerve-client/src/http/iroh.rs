//! `ureq` over iroh: each connection is one stream of the link to the server.

use std::sync::Arc;
use std::time::Duration;

use nerve_iroh::{Link, Stream};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
};

/// An agent whose requests all go to the server behind `link`.
pub(crate) fn agent_over(link: Arc<Link>, timeout: Duration) -> ureq::Agent {
    let config = super::native::config(timeout).proxy(None).build();
    ureq::Agent::with_parts(config, Streams(link), NoLookup)
}

/// The link knows where the server is.
#[derive(Debug)]
struct NoLookup;

impl Resolver for NoLookup {
    fn resolve(
        &self,
        _: &ureq::http::Uri,
        _: &ureq::config::Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut addresses = self.empty();
        addresses.push(([0, 0, 0, 0], 0).into());
        Ok(addresses)
    }
}

struct Streams(Arc<Link>);

impl std::fmt::Debug for Streams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Streams")
    }
}

impl Connector for Streams {
    type Out = OverStream;

    fn connect(
        &self,
        details: &ConnectionDetails,
        _: Option<()>,
    ) -> Result<Option<OverStream>, ureq::Error> {
        let opened = within(details.timeout, async {
            self.0.open().await.map_err(std::io::Error::other)
        });
        Ok(Some(OverStream {
            stream: opened?,
            buffers: LazyBuffers::new(
                details.config.input_buffer_size(),
                details.config.output_buffer_size(),
            ),
            open: true,
        }))
    }
}

#[derive(Debug)]
struct OverStream {
    stream: Stream,
    buffers: LazyBuffers,
    open: bool,
}

/// Waits for `work` on the calling thread, which `ureq` blocks anyway.
fn within<T>(
    timeout: NextTimeout,
    work: impl Future<Output = std::io::Result<T>>,
) -> Result<T, ureq::Error> {
    let done = Link::block_on(async { tokio::time::timeout(*timeout.after, work).await });
    match done {
        Ok(result) => Ok(result?),
        Err(_) => Err(ureq::Error::Timeout(timeout.reason)),
    }
}

impl Transport for OverStream {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        let output = &self.buffers.output()[..amount];
        within(timeout, self.stream.write_all(output))
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        let input = self.buffers.input_append_buf();
        let read = within(timeout, self.stream.read(input))?;
        self.buffers.input_appended(read);
        self.open = read > 0;
        Ok(self.open)
    }

    fn is_open(&mut self) -> bool {
        self.open
    }
}
