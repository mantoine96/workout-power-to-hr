//! Browser <-> `workout-core` glue: file reading, FIT timestamps, the
//! read/convert/write pipeline, and triggering downloads.

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Blob, HtmlAnchorElement, Url};

use workout_core::athlete::AthleteProfile;
use workout_core::convert::{convert_workout, ConversionReport};
use workout_core::workout::read::read_workout;
use workout_core::workout::zwo::read_zwo;
use workout_core::workout::Workout;

/// Number of seconds between the Unix epoch (1970-01-01) and the FIT epoch
/// (1989-12-31 00:00:00 UTC). FIT timestamps are seconds since the FIT epoch.
const FIT_EPOCH_OFFSET: u32 = 631_065_600;

/// Current time as a FIT timestamp (seconds since the FIT epoch).
pub fn fit_now() -> u32 {
    (js_sys::Date::now() / 1000.0) as u32 - FIT_EPOCH_OFFSET
}

/// Read the full contents of a browser `File` into bytes.
pub async fn read_file_bytes(file: web_sys::File) -> Result<Vec<u8>, String> {
    let gloo = gloo_file::File::from(file);
    gloo_file::futures::read_as_bytes(&gloo)
        .await
        .map_err(|e| format!("could not read file: {e}"))
}

/// Run the full pipeline: parse FIT bytes into a [`Workout`], convert its power
/// targets to heart-rate targets using the athlete profile, and return both the
/// original workout and the conversion report.
///
/// The profile is assumed to already be valid; callers should call
/// [`AthleteProfile::validate`] first and surface any error to the user.
pub fn run_pipeline(
    bytes: &[u8],
    profile: &AthleteProfile,
) -> Result<(Workout, ConversionReport), String> {
    let workout = parse_workout(bytes, profile.ftp_w)?;
    let report = convert_workout(&workout, &profile.anchored_model());
    Ok((workout, report))
}

/// Parse the uploaded file into a [`Workout`], auto-detecting Zwift `.zwo`
/// (XML, power as a fraction of FTP) versus a binary `.fit` workout.
fn parse_workout(bytes: &[u8], ftp_w: u16) -> Result<Workout, String> {
    if looks_like_zwo(bytes) {
        let xml = std::str::from_utf8(bytes).map_err(|_| "ZWO file is not valid UTF-8".to_string())?;
        read_zwo(xml, ftp_w).map_err(|e| e.to_string())
    } else {
        read_workout(bytes).map_err(|e| e.to_string())
    }
}

/// Heuristic: a `.zwo` is XML whose root is `<workout_file>`; a `.fit` is binary.
fn looks_like_zwo(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(512)];
    let text = String::from_utf8_lossy(head);
    let trimmed = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    trimmed.starts_with('<') && text.contains("workout_file")
}

/// Build a `Blob` from raw bytes, create an object URL, and click a synthetic
/// anchor to trigger a browser download with the given filename.
pub fn trigger_download(filename: &str, bytes: &[u8]) -> Result<(), String> {
    let array = js_sys::Uint8Array::from(bytes);
    let sequence = js_sys::Array::new();
    sequence.push(&array.buffer());

    let blob = Blob::new_with_u8_array_sequence(&sequence)
        .map_err(|e| format!("could not create blob: {}", js_error(&e)))?;

    let url = Url::create_object_url_with_blob(&blob)
        .map_err(|e| format!("could not create object URL: {}", js_error(&e)))?;

    let result = (|| -> Result<(), String> {
        let document = web_sys::window()
            .ok_or("no window")?
            .document()
            .ok_or("no document")?;
        let anchor: HtmlAnchorElement = document
            .create_element("a")
            .map_err(|e| format!("could not create anchor: {}", js_error(&e)))?
            .dyn_into()
            .map_err(|_| "element is not an anchor".to_string())?;
        anchor.set_href(&url);
        anchor.set_download(filename);
        anchor.click();
        Ok(())
    })();

    // Always revoke the URL, even if anchoring failed.
    let _ = Url::revoke_object_url(&url);
    result
}

/// Best-effort string for a `JsValue` error.
fn js_error(value: &JsValue) -> String {
    value
        .as_string()
        .or_else(|| js_sys::JSON::stringify(value).ok().and_then(|s| s.as_string()))
        .unwrap_or_else(|| "unknown JS error".to_string())
}
