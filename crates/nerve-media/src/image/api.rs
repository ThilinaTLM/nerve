//! Async entry points: the codec work runs on blocking threads, four at a time, as
//! the addon did on Node's thread pool. A decoded frame can take half a gigabyte.

use tokio::sync::Semaphore;

use super::{
    Info, MAX_INPUT_BYTES, Options, Prepared, Transform, Transformed, image_info, prepare,
    transform_image,
};

static SLOTS: Semaphore = Semaphore::const_new(4);

async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let permit = SLOTS.acquire().await.map_err(|error| error.to_string())?;
    tokio::task::spawn_blocking(move || {
        // Held until the codec really ends, even if the caller stops waiting.
        let _permit = permit;
        work()
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Decodes the first frame, fits it inside `max_dimension` and re-encodes it under
/// `max_base64_bytes` when needed.
pub async fn prepare_async(data: Vec<u8>, options: Options) -> Result<Prepared, String> {
    if data.len() > MAX_INPUT_BYTES {
        return Err("Image exceeds the input limit".to_string());
    }
    run(move || prepare(&data, &options)).await
}

/// Crops, then resizes, then encodes.
pub async fn transform(data: Vec<u8>, ops: Transform) -> Result<Transformed, String> {
    run(move || transform_image(&data, &ops)).await
}

/// Format and dimensions from the header, without decoding pixels.
pub async fn info(data: Vec<u8>) -> Result<Info, String> {
    run(move || image_info(&data)).await
}
