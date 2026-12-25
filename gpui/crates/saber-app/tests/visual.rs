use gpui::{AppContext, HeadlessAppContext, px, size};
use saber_app::SaberApp;
use std::sync::Arc;

#[test]
fn reference_graph_renders_to_png() {
    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(platform.text_system(), Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    let window = cx
        .open_window(size(px(1180.0), px(680.0)), |_window, cx| {
            cx.new(|cx| SaberApp::new(cx))
        })
        .expect("open headless window");
    cx.run_until_parked();
    let image = cx
        .capture_screenshot(window.into())
        .expect("capture screenshot");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("visual");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("reference_graph.png");
    image.save(&path).unwrap();
    println!("wrote {}", path.display());
    // GPUI's test platform renders at a 2x scale factor.
    assert_eq!(image.width(), 2360);
    assert_eq!(image.height(), 1360);
    assert!(
        image
            .pixels()
            .any(|p| p.0[0] > 0 || p.0[1] > 0 || p.0[2] > 0)
    );
}
