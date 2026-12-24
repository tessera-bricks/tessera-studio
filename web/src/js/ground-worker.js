// The worker that works the ground of the staging out (dunes, stones, props), away from the page: the page
// sends a job (bytes), this sends back the plan (bytes). It loads the same wasm as the studio.
import init, { ground_job } from '../studio/pkg/tessera_studio.js';

const ready = init();

self.onmessage = async (e) => {
  await ready;
  const plan = ground_job(e.data);
  // an empty plan is a failure: the page then builds the ground itself
  if (plan.length === 0) self.postMessage('failed');
  else self.postMessage(plan, [plan.buffer]);
};
