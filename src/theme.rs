//! La couleur du thème de KDE (celle des icônes et de la sélection, dans kdeglobals), lue une fois au lancement.
//! Les menus sont dessinés en gris : `teinte` passe les formes, bords et traits dans cette couleur.
//! Les textes restent blancs (`Canvas::text` ajoute TELLE_QUELLE), sinon les petits sont illisibles.
use std::sync::OnceLock;

/// À ajouter à une couleur à ne pas teinter : un texte, ou la couleur d'une fenêtre Claude.
pub const TELLE_QUELLE: u32 = 1 << 24;

fn lire(texte: &str) -> Option<[u32; 3]> {
    let section = texte.split("\n[Colors:Selection]\n").nth(1)?.split("\n[").next()?;
    let val = section.lines().find_map(|l| l.strip_prefix("BackgroundNormal="))?;
    let mut c = val.split(',').map(|v| v.trim().parse().ok().filter(|v| *v < 256));
    Some([c.next()??, c.next()??, c.next()??])
}

fn est_gris(c: [u32; 3]) -> bool {
    c.iter().max().unwrap() - c.iter().min().unwrap() <= 12
}

fn appliquer(theme: [u32; 3], rgb: u32) -> u32 {
    let c = [rgb >> 16 & 0xff, rgb >> 8 & 0xff, rgb & 0xff];
    if est_gris(theme) || !est_gris(c) {
        return rgb;
    }
    let clarte = *c.iter().max().unwrap();
    let [r, v, b] = theme.map(|t| (t * clarte / 237).min(255));
    r << 16 | v << 8 | b
}

pub fn teinte(rgb: u32) -> u32 {
    static THEME: OnceLock<Option<[u32; 3]>> = OnceLock::new();
    if rgb >= TELLE_QUELLE {
        return rgb & 0xff_ffff;
    }
    let theme = THEME.get_or_init(|| {
        if cfg!(test) {
            return None;
        }
        let dossier = std::env::var("XDG_CONFIG_HOME").or_else(|_| std::env::var("HOME").map(|h| h + "/.config")).ok()?;
        lire(&std::fs::read_to_string(dossier + "/kdeglobals").ok()?)
    });
    theme.map_or(rgb, |t| appliquer(t, rgb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_gris_prennent_la_couleur() {
        let t = lire("[Colors:View]\nBackgroundNormal=1,2,3\n\n[Colors:Selection]\nBackgroundAlternate=0,0,0\nBackgroundNormal=255,51,68\n\n[WM]\n").unwrap();
        assert_eq!(appliquer(t, 0xededed), 0xff3344);
        assert_eq!(appliquer(t, 0x000000), 0x000000);
        assert_eq!(appliquer(t, 0x2e2e33), 0x360a0e);
        assert_eq!(appliquer(t, 0x22c55e), 0x22c55e);
        assert_eq!(teinte(0xe5e7eb | TELLE_QUELLE), 0xe5e7eb);
    }

    #[test]
    fn le_blanc_ne_change_rien() {
        for c in [0xffffff, 0x2e2e33, 0xff3b3b] {
            assert_eq!(appliquer([237, 237, 237], c), c);
        }
        assert!(lire("[Colors:Selection]\n").is_none());
    }
}
