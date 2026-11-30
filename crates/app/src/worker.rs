//! Một luồng nền gửi request, chỉ được tạo ở lần gửi đầu tiên.
//!
//! Lúc mở app chưa có luồng mạng, runtime tokio hay client HTTP nào: RAM lúc rảnh thấp hơn.
//! Luồng dùng runtime `current_thread` và chạy tuần tự từng request.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use rest_tool_core::{HttpClient, RequestSpec, ResponseData};

pub type JobResult = (u64, Result<ResponseData, String>);

pub struct Worker {
    jobs: Sender<(u64, RequestSpec)>,
    results: Receiver<JobResult>,
}

impl Worker {
    /// `wake` được gọi sau mỗi kết quả (trong app: `ctx.request_repaint`).
    pub fn spawn(wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, job_rx) = channel::<(u64, RequestSpec)>();
        let (result_tx, results) = channel::<JobResult>();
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
                        for (id, _) in job_rx {
                            let _ =
                                result_tx.send((id, Err(format!("không tạo được runtime: {e}"))));
                            wake();
                        }
                        return;
                    }
                };
                let client = HttpClient::new();
                for (id, spec) in job_rx {
                    let result = match &client {
                        Ok(c) => rt.block_on(c.execute(&spec)).map_err(|e| e.to_string()),
                        Err(e) => Err(e.to_string()),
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
        let _ = self.jobs.send((id, spec));
    }

    pub fn try_recv(&self) -> Option<JobResult> {
        self.results.try_recv().ok()
    }
}
