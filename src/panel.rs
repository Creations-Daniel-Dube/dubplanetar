// ***************************************************
// * Créations Daniel Dubé            Daniel Dubé    *
// * Dernières Modifications -->   2026-12-05        *
// ***************************************************
//! Un panneau du menu. Un onglet de plus : un type, et une ligne dans le registre.

use crate::state::Observation;

pub trait Panel {
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    /// Vrai quand le panneau impose Terre et interdit la vision réelle.
    fn locks_shared_view(&self) -> bool {
        false
    }
    fn ui(&mut self, ui: &mut egui::Ui, observation: &mut Observation);
}
