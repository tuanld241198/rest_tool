//! Một luồng nền cho mạng, chỉ được tạo ở lần gửi/kết nối đầu tiên.
//!
//! Lúc mở app chưa có luồng mạng, runtime tokio hay client HTTP nào: RAM lúc rảnh thấp hơn.
//! Luồng dùng runtime `current_thread`: request HTTP và kết nối Socket.IO chạy xen kẽ trên cùng
//! một luồng (mỗi việc một task), không cần runtime đa luồng.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use rest_tool_core::{
    HttpClient, ProxySettings, RequestSpec, ResponseData, SioCommand, SioEvent, socketio,
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::AbortHandle;

/// Kết quả gửi về giao diện.
#[derive(Debug)]
pub enum Output {
    /// Kết quả của request HTTP `id`.
    Http(u64, Result<ResponseData, String>),
    /// Sự kiện của kết nối Socket.IO `id`.
    Sio(u64, SioEvent),
}

enum Msg {
    Job(u64, RequestSpec),
    /// Dừng request HTTP `id` nếu nó còn chạy (bỏ kết nối, không gửi kết quả).
    Cancel(u64),
    /// Đổi proxy: bỏ client cũ, việc sau tạo client mới theo cấu hình này.
    Proxy(ProxySettings),
    /// Mở kết nối Socket.IO `id`; kết nối cũ (nếu có) bị ngắt.
    SioConnect(u64, RequestSpec),
    /// Lệnh cho kết nối Socket.IO `id` (bỏ qua nếu không phải kết nối hiện tại).
    Sio(u64, SioCommand),
}

pub struct Worker {
    jobs: UnboundedSender<Msg>,
    results: Receiver<Output>,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

impl Worker {
    /// `wake` được gọi sau mỗi kết quả (trong app: `ctx.request_repaint`).
    pub fn spawn(proxy: ProxySettings, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (jobs, mut job_rx) = unbounded_channel::<Msg>();
        let (out, results) = channel::<Output>();
        let wake: Wake = Arc::new(wake);
        thread::Builder::new()
            .name("rest-tool-net".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        // Không có runtime: trả lỗi cho mọi việc được giao.
                        let e = format!("không tạo được runtime: {e}");
                        while let Some(msg) = job_rx.blocking_recv() {
                            let o = match msg {
                                Msg::Job(id, _) => Output::Http(id, Err(e.clone())),
                                Msg::SioConnect(id, _) => {
                                    Output::Sio(id, SioEvent::Closed(e.clone()))
                                }
                                _ => continue,
                            };
                            if out.send(o).is_err() {
                                return;
                            }
                            wake();
                        }
                        return;
                    }
                };
                rt.block_on(async move {
                    let mut proxy = proxy;
                    // Tạo lười: chỉ một client sống một lúc, tạo lại khi proxy đổi.
                    let mut client: Option<Result<HttpClient, String>> = None;
                    // Kết nối Socket.IO hiện tại: id và nơi gửi lệnh.
                    let mut sio: Option<(u64, UnboundedSender<SioCommand>)> = None;
                    // Request HTTP đang chạy (mỗi request của GUI tối đa một), để huỷ được.
                    let mut http: Vec<(u64, AbortHandle)> = Vec::new();
                    while let Some(msg) = job_rx.recv().await {
                        let (id, spec, is_sio) = match msg {
                            Msg::Cancel(id) => {
                                http.retain(|(cur, h)| {
                                    if *cur == id {
                                        h.abort();
                                    }
                                    *cur != id && !h.is_finished()
                                });
                                continue;
                            }
                            Msg::Proxy(p) => {
                                if p != proxy {
                                    proxy = p;
                                    client = None;
                                }
                                continue;
                            }
                            Msg::Sio(id, cmd) => {
                                if let Some((cur, tx)) = &sio
                                    && *cur == id
                                {
                                    let _ = tx.send(cmd);
                                }
                                continue;
                            }
                            Msg::Job(id, spec) => (id, spec, false),
                            Msg::SioConnect(id, spec) => (id, spec, true),
                        };
                        let c = client
                            .get_or_insert_with(|| {
                                HttpClient::with_proxy(&proxy).map_err(|e| e.to_string())
                            })
                            .clone();
                        let (out, wake) = (out.clone(), wake.clone());
                        if is_sio {
                            // Bỏ nơi gửi lệnh của kết nối cũ: nó tự ngắt.
                            let (tx, rx) = unbounded_channel();
                            sio = Some((id, tx));
                            tokio::spawn(async move {
                                let send = |e| {
                                    let _ = out.send(Output::Sio(id, e));
                                    wake();
                                };
                                match c {
                                    Ok(c) => socketio::run(&c, &spec, rx, send).await,
                                    Err(e) => send(SioEvent::Closed(e)),
                                }
                            });
                        } else {
                            let task = tokio::spawn(async move {
                                let result = match c {
                                    Ok(c) => c.execute(&spec).await.map_err(|e| e.to_string()),
                                    Err(e) => Err(e),
                                };
                                let _ = out.send(Output::Http(id, result));
                                wake();
                            });
                            // Bỏ handle của request đã xong để danh sách không lớn dần.
                            http.retain(|(_, h)| !h.is_finished());
                            http.push((id, task.abort_handle()));
                        }
                    }
                });
            })
            .expect("tạo luồng mạng");
        Self { jobs, results }
    }

    pub fn submit(&self, id: u64, spec: RequestSpec) {
        let _ = self.jobs.send(Msg::Job(id, spec));
    }

    pub fn cancel(&self, id: u64) {
        let _ = self.jobs.send(Msg::Cancel(id));
    }

    pub fn set_proxy(&self, proxy: ProxySettings) {
        let _ = self.jobs.send(Msg::Proxy(proxy));
    }

    pub fn sio_connect(&self, id: u64, spec: RequestSpec) {
        let _ = self.jobs.send(Msg::SioConnect(id, spec));
    }

    pub fn sio_command(&self, id: u64, cmd: SioCommand) {
        let _ = self.jobs.send(Msg::Sio(id, cmd));
    }

    pub fn try_recv(&self) -> Option<Output> {
        self.results.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rest_tool_core::{SOCKET_IO, SioArg};

    use super::*;

    fn recv(w: &Worker) -> Output {
        for _ in 0..500 {
            if let Some(r) = w.try_recv() {
                return r;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("worker không trả kết quả");
    }

    fn http(w: &Worker) -> (u64, Result<ResponseData, String>) {
        match recv(w) {
            Output::Http(id, r) => (id, r),
            o => panic!("{o:?}"),
        }
    }

    fn sio(w: &Worker) -> (u64, SioEvent) {
        match recv(w) {
            Output::Sio(id, e) => (id, e),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn set_proxy_applies_to_next_request() {
        let proxy = testkit::http_server();
        let target = "http://127.0.0.1:1/hello";
        let w = Worker::spawn(ProxySettings::off(), || {});

        w.submit(1, RequestSpec::get(target));
        let (id, r) = http(&w);
        assert_eq!(id, 1);
        assert!(r.is_err(), "Off: không qua proxy nên không kết nối được");

        // Đích là host nội bộ: tắt tự đi thẳng để request phải qua proxy (task 027).
        let mut custom = ProxySettings::custom(proxy.url(""));
        custom.direct_internal = false;
        w.set_proxy(custom);
        w.submit(2, RequestSpec::get(target));
        let (id, r) = http(&w);
        assert_eq!(id, 2);
        assert_eq!(r.unwrap().body, "hello");

        w.set_proxy(ProxySettings::off());
        w.submit(3, RequestSpec::get(target));
        assert!(http(&w).1.is_err());
    }

    #[test]
    fn cancel_drops_running_request_without_result() {
        let web = testkit::http_server();
        let w = Worker::spawn(ProxySettings::off(), || {});

        w.submit(1, RequestSpec::get(web.url("/slow/1500")));
        w.submit(3, RequestSpec::get(web.url("/slow/400"))); // chạy song song với 1
        thread::sleep(Duration::from_millis(100)); // để request kịp chạy
        w.cancel(1);
        w.cancel(9); // id lạ: bỏ qua
        w.submit(2, RequestSpec::get(web.url("/hello")));
        let (id, r) = http(&w);
        assert_eq!(id, 2);
        assert_eq!(r.unwrap().body, "hello");
        // Huỷ 1 không ảnh hưởng request song song 3.
        let (id, r) = http(&w);
        assert_eq!(id, 3);
        assert!(r.is_ok());

        // Request 1 đã bị dừng: quá thời gian nó lẽ ra trả về vẫn không có kết quả.
        thread::sleep(Duration::from_millis(2000));
        assert!(
            w.try_recv().is_none(),
            "request đã huỷ không được trả kết quả"
        );
    }

    fn sio_spec(url: String) -> RequestSpec {
        RequestSpec {
            method: SOCKET_IO.into(),
            url,
            socketio: Some(Box::default()),
            ..Default::default()
        }
    }

    #[test]
    fn socketio_and_http_share_the_one_network_thread() {
        let server = testkit::socketio_server(25_000);
        let web = testkit::http_server();
        let w = Worker::spawn(ProxySettings::off(), || {});

        w.sio_connect(7, sio_spec(server.url()));
        assert!(matches!(sio(&w), (7, SioEvent::Connected { .. })));
        assert!(matches!(sio(&w), (7, SioEvent::Event { name, .. }) if name == "hello"));

        // Kết nối đang mở vẫn gửi HTTP được.
        w.submit(1, RequestSpec::get(web.url("/hello")));
        assert_eq!(http(&w).1.unwrap().body, "hello");

        // Lệnh cho id cũ bị bỏ qua; lệnh đúng id được chuyển tới kết nối.
        w.sio_command(
            6,
            SioCommand::Emit {
                event: "echo".into(),
                args: vec![SioArg::json("1")],
                ack: false,
            },
        );
        w.sio_command(
            7,
            SioCommand::Emit {
                event: "echo".into(),
                args: vec![SioArg::json("2")],
                ack: false,
            },
        );
        assert!(matches!(sio(&w), (7, SioEvent::Sent { args, .. }) if args == ["2"]));
        assert!(matches!(sio(&w), (7, SioEvent::Event { args, .. }) if args == ["2"]));

        // Kết nối mới thay kết nối cũ: kết nối cũ tự đóng.
        w.sio_connect(8, sio_spec(server.url()));
        let mut closed_old = false;
        let mut connected_new = false;
        while !(closed_old && connected_new) {
            match sio(&w) {
                (7, SioEvent::Closed(_)) => closed_old = true,
                (8, SioEvent::Connected { .. }) => connected_new = true,
                _ => {}
            }
        }
        w.sio_command(8, SioCommand::Disconnect);
        loop {
            if let (8, SioEvent::Closed(r)) = sio(&w) {
                assert_eq!(r, "đã ngắt kết nối");
                break;
            }
        }
    }
}
