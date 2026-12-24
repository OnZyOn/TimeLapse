//! Karta označených fotografií: označit, upravit, dopočítat zbytek sekvence.
use crate::aplikace::Aplikace;
use eframe::egui::Ui;

impl Aplikace {
    /// Vzestupně řazené označené snímky.
    pub fn oznacene(&self) -> Vec<usize> {
        self.osa.vyber().cloned().into_iter().flatten().collect()
    }
    /// Nahoře v panelu úprav místo dosavadního řádku `dosah`.
    pub(super) fn karta_oznacenych(&mut self, _ui: &mut Ui) {}
}
