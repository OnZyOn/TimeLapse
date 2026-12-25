use crate::aplikace::Aplikace;
use eframe::egui::Ui;
impl Aplikace {
    pub(super) fn panel_rozpocet(&mut self, ui: &mut Ui) {
        crate::prvky::nadpis(ui, jadro::t!("Plynulé změny", "Smooth transitions"));
        crate::prvky::odstavec(
            ui,
            jadro::t!(
                "Úpravy se mezi záchytnými fotkami plynule mění.",
                "Edits change smoothly between keyframes."
            ),
        );
    }
}
