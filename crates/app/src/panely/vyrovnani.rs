use crate::aplikace::Aplikace;
use eframe::egui::Ui;
impl Aplikace {
    pub(super) fn panel_vyrovnani(&mut self, ui: &mut Ui) {
        self.sekce_dronu(ui);
    }
}
