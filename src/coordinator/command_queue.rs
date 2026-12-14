use crate::prelude::*;

use {std::collections::VecDeque, std::time::Duration, tokio::time::Instant};

// Holds MQTT commands until the inverter is ready for them.
#[derive(Default)]
pub struct CommandQueue {
    inner: RefCell<Inner>,
    notify: tokio::sync::Notify,
}

#[derive(Default)]
struct Inner {
    commands: VecDeque<(Instant, mqtt::Message)>,
    closed: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Popped {
    Ready(mqtt::Message),
    Expired(mqtt::Message), // waited too long, should not be sent to the inverter
}

impl CommandQueue {
    pub const MAX_AGE: Duration = Duration::from_secs(30);
    pub const MAX_LEN: usize = 256;

    // Gives the message back if the queue is full.
    pub fn push(&self, message: mqtt::Message) -> std::result::Result<(), mqtt::Message> {
        let mut inner = self.inner.borrow_mut();
        let now = Instant::now();

        if Self::is_read(&message) {
            // If we're already going to do the same read, one reply will do for both. Don't look
            // back past anything that isn't a read though, as that could change the result.
            let same = inner
                .commands
                .iter_mut()
                .rev()
                .take_while(|(_, m)| Self::is_read(m))
                .find(|(_, m)| m.topic == message.topic && m.payload == message.payload);

            if let Some((at, _)) = same {
                debug!("merging duplicate command {:?}", message);
                *at = now;
                return Ok(());
            }
        }

        if inner.commands.len() >= Self::MAX_LEN {
            return Err(message);
        }

        inner.commands.push_back((now, message));
        self.notify.notify_one();

        Ok(())
    }

    // Wait for the next command. None once the queue is closed and empty.
    pub async fn pop(&self) -> Option<Popped> {
        loop {
            {
                let mut inner = self.inner.borrow_mut();

                if let Some((at, message)) = inner.commands.pop_front() {
                    return Some(if at.elapsed() > Self::MAX_AGE {
                        Popped::Expired(message)
                    } else {
                        Popped::Ready(message)
                    });
                }

                if inner.closed {
                    return None;
                }
            }

            self.notify.notified().await;
        }
    }

    pub fn close(&self) {
        self.inner.borrow_mut().closed = true;
        self.notify.notify_one();
    }

    fn is_read(message: &mqtt::Message) -> bool {
        matches!(message.split_cmd_topic(), Ok((_, parts)) if parts.first() == Some(&"read"))
    }
}
