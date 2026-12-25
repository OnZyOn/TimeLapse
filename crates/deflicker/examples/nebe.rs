//! Spuštění: cargo run --offline -p deflicker --example nebe
use deflicker::{najdi_nebe, zmer_s_maskou};
use jadro::Obraz;

fn main() {
    let snimek = |expozice: f32| {
        Obraz::z_funkce(160, 96, |x, y| {
            if y < 48 {
                [0.12, 0.3, 0.54].map(|p| p * expozice)
            } else if (x / 3 + y / 3).is_multiple_of(2) {
                [0.08, 0.18, 0.06]
            } else {
                [0.19, 0.37, 0.12]
            }
        })
    };
    let snimky = [snimek(1.), snimek(2.)];
    let Some(maska) = najdi_nebe(&snimky.iter().collect::<Vec<_>>()) else {
        println!("Obloha se nenašla.");
        return;
    };
    for obraz in &snimky {
        println!("Jas oblohy {:.2} EV", zmer_s_maskou(obraz, &maska).median);
    }
}
