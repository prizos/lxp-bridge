use crate::prelude::*;

use {
    async_trait::async_trait,
    serde::{Serialize, Serializer},
    std::{cell::Cell, time::Duration},
    tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        time::{timeout, Instant},
    },
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

// A new connection must receive something within this long, even if read_timeout is disabled
const VERIFY_TIMEOUT: Duration = Duration::from_secs(900);

#[derive(Eq, PartialEq, Debug, Clone)]
pub enum ChannelData {
    Connected(Serial),  // strictly speaking, these two only ever go
    Disconnect(Serial), // inverter->coordinator, but eh.
    Packet(Packet),     // this one goes both ways through the channel.
    ResetFault(Serial), // coordinator->inverter; a human says we can try connecting again
    Shutdown,
}
pub type Sender = broadcast::Sender<ChannelData>;
pub type Receiver = broadcast::Receiver<ChannelData>;

// The inverter understood a request but refused to do it; usually because it doesn't have the
// registers we asked for. Use downcast_ref to tell this apart from connection problems.
#[derive(Debug)]
pub struct Rejected(pub lxp::packet::TranslatedData);

impl std::error::Error for Rejected {}

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "inverter {} rejected request: {:?} register={} code={:?}",
            self.0.datalog, self.0.device_function, self.0.register, self.0.values
        )
    }
}

// WaitForReply {{{
#[async_trait]
pub trait WaitForReply {
    #[cfg(not(feature = "mocks"))]
    const TIMEOUT: u64 = 10;

    #[cfg(feature = "mocks")]
    const TIMEOUT: u64 = 0; // fail immediately in tests

    async fn wait_for_reply(&mut self, packet: &Packet) -> Result<Packet>;
}
#[async_trait]
impl WaitForReply for Receiver {
    async fn wait_for_reply(&mut self, packet: &Packet) -> Result<Packet> {
        let start = Instant::now();

        loop {
            match (packet, self.try_recv()) {
                (
                    Packet::TranslatedData(td),
                    Ok(ChannelData::Packet(Packet::TranslatedData(reply))),
                ) => {
                    if td.datalog == reply.datalog && td.register == reply.register {
                        if td.device_function == reply.device_function {
                            return Ok(Packet::TranslatedData(reply));
                        }
                        if reply.device_function.is_error_for(td.device_function) {
                            return Err(Rejected(reply).into());
                        }
                    }
                }
                (Packet::ReadParam(rp), Ok(ChannelData::Packet(Packet::ReadParam(reply)))) => {
                    if rp.datalog == reply.datalog && rp.register == reply.register {
                        return Ok(Packet::ReadParam(reply));
                    }
                }
                (Packet::WriteParam(wp), Ok(ChannelData::Packet(Packet::WriteParam(reply)))) => {
                    if wp.datalog == reply.datalog && wp.register == reply.register {
                        return Ok(Packet::WriteParam(reply));
                    }
                }
                (_, Ok(ChannelData::Packet(_))) => {} // TODO ReadParam and WriteParam
                (_, Ok(ChannelData::ResetFault(_))) => {} // never sent to this channel
                (_, Ok(ChannelData::Connected(_))) => {} // Breaks on channel overflow, but we have a timeout
                (_, Ok(ChannelData::Disconnect(inverter_datalog))) => {
                    if inverter_datalog == packet.datalog() {
                        bail!("inverter disconnect?");
                    }
                }
                (_, Ok(ChannelData::Shutdown)) => bail!("shutting down"),
                (_, Err(broadcast::error::TryRecvError::Empty)) => {} // ignore and loop
                (_, Err(err)) => bail!("try_recv error: {:?}", err),
            }
            if start.elapsed().as_secs() > Self::TIMEOUT {
                bail!("wait_for_reply {:?} - timeout", packet);
            }

            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }
} // }}}

// Serial {{{
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Serial([u8; 10]);

impl Serial {
    pub fn new(input: &[u8]) -> Result<Self> {
        Ok(Self(input.try_into()?))
    }

    pub fn default() -> Self {
        Self([0; 10])
    }

    pub fn data(&self) -> [u8; 10] {
        self.0
    }
}

impl Serialize for Serial {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl std::str::FromStr for Serial {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() != 10 {
            return Err(anyhow!("{} must be exactly 10 characters", s));
        }

        let mut r: [u8; 10] = Default::default();
        r.copy_from_slice(s.as_bytes());
        Ok(Self(r))
    }
}

impl std::fmt::Display for Serial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", String::from_utf8_lossy(&self.0))
    }
}

impl std::fmt::Debug for Serial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", String::from_utf8_lossy(&self.0))
    }
} // }}}

pub struct Inverter {
    config: ConfigWrapper,
    host: String,
    port: u16,
    channels: Channels,
}

impl Inverter {
    pub fn new(config: ConfigWrapper, inverter: &config::Inverter, channels: Channels) -> Self {
        // remember which inverter this instance is for
        let host = inverter.host().to_string();

        Self {
            config,
            host,
            port: inverter.port(),
            channels,
        }
    }

    pub fn config(&self) -> config::Inverter {
        self.config
            .enabled_inverter_at(&self.host, self.port)
            .expect("can't find my inverter")
    }

    // If we lose the connection, reconnect once. If that fails, or doesn't result in a connection
    // which stays healthy, stop and wait for a human.
    pub async fn start(&self) -> Result<()> {
        let mut reconnect = lxp::reconnect::Reconnect::default();

        self.publish_state("connecting");

        loop {
            let last_packet = Cell::new(None);
            let mut connected_at = None;

            let err = match self.connect().await {
                Ok(stream) => {
                    connected_at = Some(Instant::now());
                    match self.communicate(stream, &last_packet).await {
                        Ok(()) => break,
                        Err(err) => err,
                    }
                }
                Err(err) => err,
            };

            let datalog = self.config().datalog();
            error!("inverter {}: {}", datalog, err);

            // kill any waiting readers. an error only means that there weren't any
            let _ = self
                .channels
                .from_inverter
                .send(ChannelData::Disconnect(datalog));

            let healthy_for = match (connected_at, last_packet.get()) {
                (Some(from), Some(to)) => to - from,
                _ => Duration::ZERO,
            };

            if reconnect.allowed(healthy_for) {
                let delay = self.config().reconnect_delay();
                info!(
                    "inverter {}: reconnecting once, in {}s",
                    datalog,
                    delay.as_secs()
                );
                self.publish_state("connecting");
                tokio::time::sleep(delay).await;
            } else {
                error!(
                    "inverter {}: FAULT: reconnecting didn't help, so not trying again. check the \
                     inverter, then publish to {}/cmd/{}/reset_fault or restart lxp-bridge",
                    datalog,
                    self.config.mqtt().namespace(),
                    datalog
                );
                if !self.wait_for_reset().await? {
                    break;
                }
                info!("inverter {}: fault reset, connecting", datalog);
                self.publish_state("connecting");
                reconnect = Default::default();
            }
        }

        Ok(())
    }

    // Wait for a human to tell us to try again. Returns false if we're shutting down instead.
    async fn wait_for_reset(&self) -> Result<bool> {
        let mut receiver = self.channels.to_inverter.subscribe();

        // only once we're subscribed, so that a quick response to this can't be missed
        self.publish_state("fault");

        loop {
            match Channels::recv(&mut receiver, "to_inverter").await? {
                ChannelData::ResetFault(datalog) if datalog == self.config().datalog() => {
                    return Ok(true)
                }
                ChannelData::Shutdown => return Ok(false),
                _ => {}
            }
        }
    }

    // Retained, so that it's obvious when someone needs to do something about a fault
    fn publish_state(&self, state: &str) {
        if self.config.mqtt().enabled() {
            let message = mqtt::Message {
                topic: format!("{}/connection", self.config().datalog()),
                retain: true,
                payload: state.to_string(),
            };

            // an error only means that nobody is interested
            let _ = self
                .channels
                .to_mqtt
                .send(mqtt::ChannelData::Message(message));
        }
    }

    pub fn stop(&self) {
        let _ = self.channels.to_inverter.send(ChannelData::Shutdown);
    }

    async fn connect(&self) -> Result<tokio::net::TcpStream> {
        use net2::TcpStreamExt; // for set_keepalive

        info!(
            "connecting to inverter {} at {}:{}",
            self.config().datalog(),
            self.config().host(),
            self.config().port()
        );

        let inverter_hp = (self.config().host().to_owned(), self.config().port());

        let stream = timeout(CONNECT_TIMEOUT, tokio::net::TcpStream::connect(inverter_hp))
            .await
            .map_err(|_| anyhow!("timed out connecting"))??;
        let std_stream = stream.into_std()?;
        std_stream.set_keepalive(Some(Duration::new(60, 0)))?;

        Ok(tokio::net::TcpStream::from_std(std_stream)?)
    }

    // last_packet is updated whenever we receive something we can decode
    async fn communicate(
        &self,
        stream: tokio::net::TcpStream,
        last_packet: &Cell<Option<Instant>>,
    ) -> Result<()> {
        let (reader, writer) = stream.into_split();

        info!("inverter {}: connected!", self.config().datalog());

        // an error here only means nobody is interested
        let _ = self
            .channels
            .from_inverter
            .send(ChannelData::Connected(self.config().datalog()));

        futures::try_join!(self.sender(writer), self.receiver(reader, last_packet))?;

        Ok(())
    }

    // inverter -> coordinator
    async fn receiver(
        &self,
        mut socket: tokio::net::tcp::OwnedReadHalf,
        last_packet: &Cell<Option<Instant>>,
    ) -> Result<()> {
        use {bytes::BytesMut, tokio_util::codec::Decoder};

        let mut buf = BytesMut::new();
        let mut decoder = lxp::packet_decoder::PacketDecoder::new();

        let connected_at = Instant::now();

        loop {
            // read_buf appends to buf rather than overwrite existing data
            let future = socket.read_buf(&mut buf);
            let read_timeout = match (self.config().read_timeout(), last_packet.get()) {
                (0, None) => Some(VERIFY_TIMEOUT),
                (0, Some(_)) => None,
                (seconds, _) => Some(Duration::from_secs(seconds)),
            };
            let len = if let Some(read_timeout) = read_timeout {
                // bytes we can't decode don't count as having received something
                let since = last_packet.get().unwrap_or(connected_at);
                match tokio::time::timeout_at(since + read_timeout, future).await {
                    Ok(r) => r,
                    Err(_) => bail!("no data for {} seconds", read_timeout.as_secs()),
                }
            } else {
                future.await
            }?;

            if len == 0 {
                while let Some(packet) = decoder.decode_eof(&mut buf)? {
                    self.handle_incoming_packet(packet)?;
                }
                break;
            }

            while let Some(packet) = decoder.decode(&mut buf)? {
                if last_packet.replace(Some(Instant::now())).is_none() {
                    info!("inverter {}: receiving data", self.config().datalog());
                    self.publish_state("connected");
                }
                self.handle_incoming_packet(packet.clone())?;

                self.compare_datalog(packet.datalog()); // all packets have datalog serial
                if let Packet::TranslatedData(td) = packet {
                    // only TranslatedData has inverter serial
                    self.compare_inverter(td.inverter);
                };
            }
        }

        Err(anyhow!("lost connection"))
    }

    fn handle_incoming_packet(&self, packet: Packet) -> Result<()> {
        // bytes received are logged in packet_decoder, no need here
        //debug!("inverter {}: RX {:?}", self.config.datalog, packet);

        if self.config().heartbeats()
            && packet.tcp_function() == lxp::packet::TcpFunction::Heartbeat
        {
            self.channels
                .to_inverter
                .send(ChannelData::Packet(packet.clone()))?;
        }

        self.channels
            .from_inverter
            .send(ChannelData::Packet(packet))?;

        Ok(())
    }

    // coordinator -> inverter
    async fn sender(&self, mut socket: tokio::net::tcp::OwnedWriteHalf) -> Result<()> {
        let mut receiver = self.channels.to_inverter.subscribe();

        use ChannelData::*;

        loop {
            match Channels::recv(&mut receiver, "to_inverter").await? {
                Shutdown => break,
                // this doesn't actually happen yet; (Dis)connect is never sent to this channel
                Connected(_) => {}
                ResetFault(_) => {} // we're connected, so there's nothing to reset
                Disconnect(_) => bail!("sender exiting due to ChannelData::Disconnect"),
                Packet(packet) => {
                    // this works, but needs more thought. because we only fix it here, immediately
                    // before transmission, calls to wait_for_reply with the original serials will
                    // never complete. ideally we need to pass the fixed packet back?
                    //self.fix_outgoing_packet_serials(&mut packet);

                    if packet.datalog() == self.config().datalog() {
                        //debug!("inverter {}: TX {:?}", self.config.datalog, packet);
                        let bytes = lxp::packet::TcpFrameFactory::build(&packet);
                        debug!("inverter {}: TX {:?}", self.config().datalog(), bytes);
                        timeout(WRITE_TIMEOUT, socket.write_all(&bytes))
                            .await
                            .map_err(|_| anyhow!("timed out writing"))??;
                    }
                }
            }
        }

        info!("inverter {}: sender exiting", self.config().datalog());

        Ok(())
    }

    /* TODO. need to solve wait_for_reply hanging when we fix the serials.. */
    /*
    #[allow(dead_code)]
    fn fix_outgoing_packet_serials(&self, packet: &mut Packet) {
        let ob = self.serials.borrow();
        if packet.datalog() != ob.datalog {
            warn!(
                "fixing datalog in outgoing packet from {} to {}",
                packet.datalog(),
                ob.datalog
            );
            packet.set_datalog(ob.datalog);
        }

        if let Some(inverter) = packet.inverter() {
            if inverter != ob.inverter {
                warn!(
                    "fixing serial in outgoing packet from {} to {}",
                    inverter, ob.inverter
                );
                packet.set_inverter(ob.inverter);
            }
        }
    }
    */

    fn compare_datalog(&self, packet: Serial) {
        if packet != self.config().datalog() {
            warn!(
                "datalog serial mismatch found; packet={}, config={} - please check config!",
                packet,
                self.config().datalog()
            );
            // uncomment this when I fix serials in outgoing packets?
            //self.config.datalog = packet;
        }
    }

    fn compare_inverter(&self, packet: Serial) {
        if packet != self.config().serial() {
            warn!(
                "inverter serial mismatch found; packet={}, config={} - please check config!",
                packet,
                self.config().serial()
            );
            // uncomment this when I fix serials in outgoing packets?
            //self.config.serial = packet;
        }
    }
}
