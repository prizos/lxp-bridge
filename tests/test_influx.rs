mod common;
use common::*;

#[tokio::test]
async fn sends_http_request() {
    common_setup();

    let mut server = mockito::Server::new();
    let mock = server
        .mock("POST", "/write")
        .match_query(Matcher::UrlEncoded("db".to_owned(), "lxp".to_owned()))
        .with_status(204)
        .match_body("inputs,datalog=BA12345678 p_pv=250i,soc=100i,v_bat=52.4 1000000000")
        .create();

    let config = Factory::example_config_wrapped();
    //config.set_influx_url(server.url());
    config.influx_mut().url = server.url();
    let channels = Channels::new();

    let influx = Influx::new(config, channels.clone());

    let tf = async {
        let json =
            json!({ "time": 1, "datalog": "BA12345678", "soc": 100, "p_pv": 250, "v_bat": 52.4 });
        channels
            .to_influx
            .send(influx::ChannelData::InputData(json))?;
        channels.to_influx.send(influx::ChannelData::Shutdown)?;
        Ok(())
    };

    futures::try_join!(influx.start(), tf).unwrap();

    mock.assert();
}

// A server that accepts connections but never replies must not stop us for good.
#[tokio::test(start_paused = true)]
async fn retries_a_server_that_never_replies() {
    common_setup();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let config = Factory::example_config_wrapped();
    config.influx_mut().url = format!("http://{}", listener.local_addr().unwrap());
    let channels = Channels::new();

    let influx = Influx::new(config, channels.clone());

    let tf = async {
        let mut open = Vec::new();
        for _ in 0..2 {
            // the first send, then its retry once it has timed out
            let (socket, _) = listener.accept().await.unwrap();
            open.push(socket);
        }
    };

    let send = async {
        // wait for start() to subscribe
        while channels
            .to_influx
            .send(influx::ChannelData::InputData(
                json!({ "time": 1, "datalog": "BA12345678", "soc": 100 }),
            ))
            .is_err()
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        std::future::pending::<()>().await
    };

    let started = tokio::time::Instant::now();
    tokio::select! {
        _ = tf => {},
        r = influx.start() => panic!("influx stopped: {:?}", r),
        _ = send => {},
        // generous, as the paused clock jumps ahead whenever we're waiting for real sockets, so a
        // busy machine can see several timeouts before the first connection is accepted
        _ = tokio::time::sleep(std::time::Duration::from_secs(86400)) => panic!("never retried"),
    }
    assert!(started.elapsed() >= std::time::Duration::from_secs(30));
}
