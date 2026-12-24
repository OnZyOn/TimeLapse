use eframe::{egui, egui_wgpu};
use std::sync::Arc;
use timelapse::{
    aplikace::*,
    nabidka,
    soubory::{Nastaveni, Prostredi},
};

fn main() -> eframe::Result {
    let prostredi = Prostredi::vychozi();
    Nastaveni::nacti(&prostredi).pouzij_jazyk();
    let k_vymene = KVymene::default();
    let k = k_vymene.clone();
    let mut wgpu = egui_wgpu::WgpuConfiguration::default();
    if let egui_wgpu::WgpuSetup::CreateNew(s) = &mut wgpu.wgpu_setup {
        // Fotografie a mezivýsledky jsou větší než výchozí meze egui.
        s.device_descriptor = Arc::new(|a| wgpu::DeviceDescriptor {
            label: Some("TimeLapse"),
            required_limits: a.limits(),
            ..Default::default()
        });
        s.power_preference = wgpu::PowerPreference::HighPerformance;
    }
    let volby = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TimeLapse")
            .with_inner_size([1512., 920.])
            .with_min_inner_size([1100., 700.])
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            // Prázdná ikona znamená, že platí ta z balíčku aplikace, ne výchozí z eframe.
            .with_icon(egui::IconData::default()),
        wgpu_options: wgpu,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "TimeLapse",
        volby,
        Box::new(move |cc| {
            nabidka::vytvor(&cc.egui_ctx);
            let mut aplikace = Aplikace::nova(cc, prostredi, k);
            let args: Vec<_> = std::env::args_os().skip(1).collect();
            if args.iter().any(|a| a == "--po-aktualizaci") {
                aplikace.argumenty_aktualizace = Some(args);
            }
            Ok(Box::new(aplikace))
        }),
    )?;
    // Výměna aplikace až po zavření okna, jinak by běžely dvě najednou.
    if let Some(p) = k_vymene.lock().ok().and_then(|mut p| p.take())
        && let Err(e) = p.vymen_a_spust()
    {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(jadro::t!("Aktualizace se nepovedla", "Update failed"))
            .set_description(e.to_string())
            .set_buttons(rfd::MessageButtons::OkCustom(
                jadro::t!("Zavřít", "Close").into(),
            ))
            .show();
    }
    Ok(())
}
