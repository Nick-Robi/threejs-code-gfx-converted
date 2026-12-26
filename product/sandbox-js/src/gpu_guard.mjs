const pendingByDevice = new WeakMap();

export class GpuValidationError extends Error {}

export function guardGpuDevice(device) {
  if (!device || pendingByDevice.has(device)) return;
  const pending = [];
  pendingByDevice.set(device, pending);
  // WHY(platform): Three.js pops WebGPU error scopes and can resolve compilation even when a pipeline failed.
  const pop = device.popErrorScope.bind(device);
  device.popErrorScope = () => {
    const result = pop();
    pending.push(result.catch((error) => error));
    return result;
  };
  for (const name of ["createRenderPipelineAsync", "createComputePipelineAsync"]) {
    const create = device[name].bind(device);
    device[name] = (descriptor) => {
      try {
        const pipeline = create(descriptor);
        pending.push(pipeline.then(() => null, (error) => error));
        return pipeline;
      } catch (error) {
        pending.push(error);
        throw error;
      }
    };
  }
  device.addEventListener("uncapturederror", (event) => pending.push(event.error));
}

export async function assertNoGpuErrors(device, label) {
  const pending = device && pendingByDevice.get(device);
  if (!pending) return;
  let error;
  while (pending.length) {
    const results = await Promise.all(pending.splice(0));
    error ??= results.find(Boolean);
  }
  if (error) throw new GpuValidationError(`WebGPU rejected ${label}: ${error.message}`);
}
