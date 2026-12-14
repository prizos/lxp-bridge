use crate::prelude::*;

#[derive(Debug, Clone)]
pub struct Channels {
    pub from_inverter: broadcast::Sender<lxp::inverter::ChannelData>,
    pub to_inverter: broadcast::Sender<lxp::inverter::ChannelData>,
    pub from_mqtt: broadcast::Sender<mqtt::ChannelData>,
    pub to_mqtt: broadcast::Sender<mqtt::ChannelData>,
    pub to_influx: broadcast::Sender<influx::ChannelData>,
    pub to_database: broadcast::Sender<database::ChannelData>,

    // not a channel, but anything that sends to_inverter needs to share this
    pub sessions: lxp::session::Sessions,
}

impl Default for Channels {
    fn default() -> Self {
        Self::new()
    }
}

impl Channels {
    pub fn new() -> Self {
        Self {
            from_inverter: Self::channel(),
            to_inverter: Self::channel(),
            from_mqtt: Self::channel(),
            to_mqtt: Self::channel(),
            to_influx: Self::channel(),
            to_database: Self::channel(),
            sessions: Default::default(),
        }
    }

    fn channel<T: Clone>() -> broadcast::Sender<T> {
        broadcast::channel(2048).0 // we only need tx half
    }

    // Receive from a channel, carrying on if we were too slow and missed some messages. Long
    // running receivers should use this; losing old messages is better than exiting.
    pub async fn recv<T: Clone>(receiver: &mut broadcast::Receiver<T>, name: &str) -> Result<T> {
        loop {
            match receiver.recv().await {
                Ok(data) => return Ok(data),
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    warn!("{} receiver is too slow, lost {} messages", name, n)
                }
                Err(err) => bail!("{} receiver: {}", name, err),
            }
        }
    }
}
