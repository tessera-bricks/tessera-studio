//! The ground of the staging worked out in a worker of the browser (`web/src/js/ground-worker.js`, which loads this
//! same wasm and calls `ground_job`): dragging a setting no longer freezes the page while the ground is rebuilt.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use tessera_render::GroundBuilder;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{MessageEvent, Worker, WorkerOptions, WorkerType};

pub struct WorkerBuilder {
    worker: Worker,
    answers: Rc<RefCell<VecDeque<Vec<u8>>>>,
    failed: Rc<Cell<bool>>,
    // the handlers live as long as the worker does
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    _on_error: Closure<dyn FnMut(web_sys::Event)>,
}

impl WorkerBuilder {
    /// Starts the worker (`script`: its address). None when the browser has no workers.
    pub fn new(script: &str) -> Option<WorkerBuilder> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options(script, &options).ok()?;
        let answers: Rc<RefCell<VecDeque<Vec<u8>>>> = Default::default();
        let failed = Rc::new(Cell::new(false));
        let queue = answers.clone();
        let flag = failed.clone();
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            // an answer is the plan's bytes; anything else (an error message) means the worker cannot do it
            match e.data().dyn_into::<js_sys::Uint8Array>() {
                Ok(bytes) => queue.borrow_mut().push_back(bytes.to_vec()),
                Err(_) => flag.set(true),
            }
        });
        let flag = failed.clone();
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| flag.set(true));
        worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        Some(WorkerBuilder { worker, answers, failed, _on_message: on_message, _on_error: on_error })
    }
}

impl GroundBuilder for WorkerBuilder {
    fn start(&mut self, job: Vec<u8>) {
        let bytes = js_sys::Uint8Array::from(job.as_slice());
        if self.worker.post_message(&bytes).is_err() {
            self.failed.set(true);
        }
    }

    fn poll(&mut self) -> Option<Vec<u8>> {
        self.answers.borrow_mut().pop_front()
    }

    fn usable(&self) -> bool {
        !self.failed.get()
    }
}

impl Drop for WorkerBuilder {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}
