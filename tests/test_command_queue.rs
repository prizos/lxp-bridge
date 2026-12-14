mod common;
use common::*;

use {
    coordinator::command_queue::{CommandQueue, Popped},
    std::time::Duration,
};

fn message(topic: &str, payload: &str) -> mqtt::Message {
    mqtt::Message {
        topic: format!("cmd/all/{}", topic),
        retain: false,
        payload: payload.to_owned(),
    }
}

async fn pop_all(queue: CommandQueue) -> Vec<Popped> {
    queue.close();
    let mut r = Vec::new();
    while let Some(popped) = queue.pop().await {
        r.push(popped);
    }
    r
}

#[tokio::test]
async fn merges_only_equivalent_reads() {
    let read = message("read/hold/21", "1");
    let other_payload = message("read/hold/21", "2");
    let set = message("set/ac_charge", "ON");

    let queue = CommandQueue::default();
    for m in [
        &read,
        &other_payload,
        &read, // merged
        &set,
        &read, // not merged, result might be different after set
        &set,  // sets are never merged
    ] {
        queue.push(m.clone()).unwrap();
    }

    let expected: Vec<_> = [&read, &other_payload, &set, &read, &set]
        .iter()
        .map(|m| Popped::Ready((*m).clone()))
        .collect();
    assert_eq!(pop_all(queue).await, expected);
}

#[tokio::test(start_paused = true)]
async fn expires_old_commands() {
    let old = message("set/ac_charge", "ON");
    let new = message("set/ac_charge", "OFF");

    let queue = CommandQueue::default();
    queue.push(old.clone()).unwrap();
    tokio::time::sleep(Duration::from_secs(20)).await;
    queue.push(new.clone()).unwrap();
    tokio::time::sleep(Duration::from_secs(11)).await;

    assert_eq!(
        pop_all(queue).await,
        vec![Popped::Expired(old), Popped::Ready(new)]
    );
}

#[tokio::test]
async fn refuses_when_full() {
    let set = message("set/ac_charge", "ON");

    let queue = CommandQueue::default();
    for _ in 0..CommandQueue::MAX_LEN {
        queue.push(set.clone()).unwrap();
    }
    assert_eq!(queue.push(set.clone()), Err(set));
}

#[tokio::test]
async fn pop_waits_for_push() {
    let set = message("set/ac_charge", "ON");
    let queue = CommandQueue::default();

    let (popped, _) = futures::join!(queue.pop(), async {
        tokio::task::yield_now().await;
        queue.push(set.clone()).unwrap();
    });
    assert_eq!(popped, Some(Popped::Ready(set)));
}
