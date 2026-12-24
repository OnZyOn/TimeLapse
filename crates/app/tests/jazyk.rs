//! Angličtina. Jazyk platí pro celý program, proto má vlastní soubor testů.
mod spolecne;
use jadro::Jazyk;
use timelapse::vzhled::*;

#[test]
fn cisla_tvary_a_datum() {
    jadro::nastav_jazyk(Jazyk::Anglictina);
    assert_eq!(cislo(12345.6, 1), "12,345.6");
    assert_eq!(cislo(-0.25, 2), "−0.25");
    let snimku = |n| pocet(n, ["snímek", "snímky", "snímků"], ["frame", "frames"]);
    assert_eq!(snimku(1), "1\u{a0}frame");
    assert_eq!(snimku(3), "3\u{a0}frames");
    assert_eq!(datum(1_798_111_845.).0, "Dec\u{a0}24,\u{a0}2026");
    assert_eq!(precti_cislo("12,000 K"), Some(12000.));
    assert_eq!(precti_cislo("12,345.6"), Some(12345.6));
    assert_eq!(precti_cislo("1,5"), Some(1.5));
    assert_eq!(precti_cislo("−0.25 EV"), Some(-0.25));
}

#[test]
fn obrazovky_jsou_cele_anglicky() {
    jadro::nastav_jazyk(Jazyk::Anglictina);
    spolecne::obrazovky();
}
