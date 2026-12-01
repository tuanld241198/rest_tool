//! Một luồng nền gửi request, chỉ được tạo ở lần gửi đầu tiên.
//!
//! Lúc mở app chưa có luồng mạng, runtime tokio hay client HTTP nào: RAM lúc rảnh thấp hơn.
//! Luồng dùng runtime `current_thread` và chạy tuần tự từng request.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use rest_tool_core::{HttpClient, ProxySettings, RequestSpec, ResponseData};

pub type JobResult = (u64, Result<ResponseData, String>);

enum Msg {
    Job(u64, RequestSpec),
    /// Đổi proxy: bỏ client cũ, request sau tạo client mới theo cấu hình này.
    Proxy(ProxySettings),
}

pub struct Worker {
    jobs: Sender<Msg>,
    results: Receiver<JobResult>,
}

impl Worker {
    /// `wake` được gọi sau mỗi kết quả (trong app: `ctx.request_repaint`).
    pub fn spawn(proxy: ProxySettings, wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, job_rx) = channel::<Msg>();
        let (result_tx, results) = channel::<JobResult>();
        thread::Builder::new()
            .name("rest-tool-net".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| format!("không tạo được runtime: {e}"));
                let mut proxy = proxy;
                // Tạo lười: chỉ một client sống một lúc, tạo lại khi proxy đổi.
                let mut client: Option<Result<HttpClient, String>> = None;
                for msg in job_rx {
                    let (id, spec) = match msg {
                        Msg::Proxy(p) => {
                            if p != proxy {
                                proxy = p;
                                client = None;
                            }
                            continue;
                        }
                        Msg::Job(id, spec) => (id, spec),
                    };
                    let c = client.get_or_insert_with(|| {
                        HttpClient::with_proxy(&proxy).map_err(|e| e.to_string())
                    });
                    let result = match (&rt, &*c) {
                        (Ok(rt), Ok(c)) => rt.block_on(c.execute(&spec)).map_err(|e| e.to_string()),
                        (Err(e), _) | (_, Err(e)) => Err(e.clone()),
                    };
                    if result_tx.send((id, result)).is_err() {
                        break;
                    }
                    wake();
                }
            })
            .expect("tạo luồng mạng");
        Self { jobs, results }
    }

    pub fn submit(&self, id: u64, spec: RequestSpec) {
        let _ = self.jobs.send(Msg::Job(id, spec));
    }

    pub fn set_proxy(&self, proxy: ProxySettings) {
        let _ = self.jobs.send(Msg::Proxy(proxy));
    }

    pub fn try_recv(&self) -> Option<JobResult> {
        self.results.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn recv(w: &Worker) -> JobResult {
        for _ in 0..500 {
            if let Some(r) = w.try_recv() {
                return r;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("worker không trả kết quả");
    }

    #[test]
    fn set_proxy_applies_to_next_request() {
        let proxy = testkit::http_server();
        let target = "http://127.0.0.1:1/hello";
        let w = Worker::spawn(ProxySettings::off(), || {});

        w.submit(1, RequestSpec::get(target));
        let (id, r) = recv(&w);
        assert_eq!(id, 1);
        assert!(r.is_err(), "Off: không qua proxy nên không kết nối được");

        w.set_proxy(ProxySettings::custom(proxy.url("")));
        w.submit(2, RequestSpec::get(target));
        let (id, r) = recv(&w);
        assert_eq!(id, 2);
        assert_eq!(r.unwrap().body, "hello");

        w.set_proxy(ProxySettings::off());
        w.submit(3, RequestSpec::get(target));
        assert!(recv(&w).1.is_err());
    }
}
