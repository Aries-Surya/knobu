//! Local media command builders powered by FFmpeg.

use std::path::Path;

pub const IMAGE_FORMATS: &[&str] = &["webp", "png", "jpg", "avif", "bmp"];

pub const IMAGE_RESIZE_PRESETS: &[(&str, &str, i32)] = &[
    ("small", "Small (fit 854 px)", 854),
    ("medium", "Medium (fit 1366 px)", 1366),
    ("large", "Large (fit 1920 px)", 1920),
    ("half", "50% Scale", -50),
];

pub fn build_compress_cmd(src: &Path, dst: &Path, crf: u32) -> Vec<String> {
    vec![
        "ffmpeg".into(), "-y".into(), "-i".into(), src.to_string_lossy().into(),
        "-c:v".into(), "libx264".into(), "-preset".into(), "medium".into(),
        "-crf".into(), crf.to_string(),
        "-c:a".into(), "aac".into(), "-b:a".into(), "128k".into(),
        "-movflags".into(), "+faststart".into(),
        dst.to_string_lossy().into(),
    ]
}

pub fn build_gif_cmd(src: &Path, dst: &Path, fps: u32, width: u32) -> Vec<String> {
    let vf = format!(
        "fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
    );
    vec![
        "ffmpeg".into(), "-y".into(), "-i".into(), src.to_string_lossy().into(),
        "-vf".into(), vf, "-loop".into(), "0".into(),
        dst.to_string_lossy().into(),
    ]
}

pub fn build_image_resize_cmd(src: &Path, dst: &Path, size_spec: i32) -> Vec<String> {
    let vf = if size_spec < 0 {
        let pct = size_spec.unsigned_abs() as f64 / 100.0;
        format!("scale=round(iw*{pct}):round(ih*{pct})")
    } else {
        format!("scale='min(iw,{size_spec})':-2")
    };
    vec![
        "ffmpeg".into(), "-y".into(), "-i".into(), src.to_string_lossy().into(),
        "-vf".into(), vf,
        dst.to_string_lossy().into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_ffmpeg_commands() {
        let c = build_compress_cmd(Path::new("a.mp4"), Path::new("b.mp4"), 24);
        assert!(c.contains(&"libx264".to_string()));
        let g = build_gif_cmd(Path::new("a.mp4"), Path::new("a.gif"), 12, 640);
        assert!(g.iter().any(|x| x.contains("palettegen")));
        let r = build_image_resize_cmd(Path::new("a.png"), Path::new("b.png"), -50);
        assert!(r.iter().any(|x| x.contains("0.5")));
    }
}
