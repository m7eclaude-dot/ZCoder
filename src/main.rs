#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod agent;
mod mcp;
mod ui;

fn app_icon() -> eframe::egui::IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let px = x as f32;
            let py = y as f32;
            let segment = |ax: f32, ay: f32, bx: f32, by: f32| {
                let t = (((px - ax) * (bx - ax) + (py - ay) * (by - ay))
                    / ((bx - ax).powi(2) + (by - ay).powi(2)))
                .clamp(0.0, 1.0);
                ((px - ax - t * (bx - ax)).powi(2) + (py - ay - t * (by - ay)).powi(2)).sqrt()
            };
            let z = segment(17.0, 19.0, 47.0, 19.0)
                .min(segment(47.0, 19.0, 17.0, 45.0))
                .min(segment(17.0, 45.0, 47.0, 45.0));
            let color = if z < 2.4 {
                [137, 195, 155, 255]
            } else {
                [23, 25, 27, 255]
            };
            rgba.extend_from_slice(&color);
        }
    }
    eframe::egui::IconData {
        rgba,
        width: 64,
        height: 64,
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(app_icon())
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([780.0, 540.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ZCoder",
        options,
        Box::new(|cc| Ok(Box::new(ui::Workspace::new(cc)))),
    )
}
