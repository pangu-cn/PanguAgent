#[cfg(feature = "gui")]
mod gui {
    pub struct PanguApp;
    impl eframe::App for PanguApp {
        fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
            eframe::egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Pangu Agent");
                ui.label("边界审计与单次审批界面骨架；执行仍须经过 pangu-agent L1–L4。");
            });
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(feature = "gui")]
    {
        eframe::run_native(
            "Pangu Agent",
            eframe::NativeOptions::default(),
            Box::new(|_cc| Ok(Box::new(gui::PanguApp))),
        )?;
    }
    #[cfg(not(feature = "gui"))]
    {
        println!("pangu-desktop scaffold ready (rebuild with --features gui for egui window; approvals are AllowOnce/Reject only)");
    }
    Ok(())
}
