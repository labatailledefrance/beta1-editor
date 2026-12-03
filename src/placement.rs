//! Aperçu du placement : où le serveur posera les membres d'un groupe, et quel objet
//! est sous le curseur (logique pure).
//!
//! Le serveur (`beta1-server`, `unites::places_espacees`) pose chaque membre sur une case
//! de 2 m praticable à pied, hors de l'eau, en anneaux carrés autour du point, à l'écart
//! du véhicule (3 m pour un soldat) des membres déjà posés. L'éditeur suit le même ordre
//! sans connaître le terrain praticable : l'aperçu est exact sur un sol dégagé ; près de
//! l'eau ou d'un bâtiment, le serveur décale les membres vers les cases libres.

use beta1_common::geo::Pos;

/// Côté d'une case du terrain (m).
pub const CASE: f32 = 2.0;
/// Cases d'une tile, par côté.
const GRID: i32 = 500;
/// Anneaux parcourus au plus autour du point.
const RAYON_DEPLOIEMENT: i32 = 50;
/// Écart d'un soldat en formation (m), sans motorisation.
pub const ECART_FORMATION: f32 = 3.0;

/// Cases de l'anneau carré de rayon `r`, dans l'ordre du serveur.
fn anneau(r: i32) -> Vec<(i32, i32)> {
    if r == 0 {
        return vec![(0, 0)];
    }
    let mut c = Vec::with_capacity(8 * r as usize);
    for d in -r..r {
        c.push((d, -r));
        c.push((r, d));
        c.push((-d, r));
        c.push((-r, -d));
    }
    c
}

/// Places de `n` membres autour de `centre`, à `ecart` m au moins les unes des autres,
/// comme le serveur sur un sol entièrement praticable ; dans la tile du centre.
pub fn places(centre: Pos, n: usize, ecart: f32) -> Vec<Pos> {
    let mut places: Vec<Pos> = Vec::with_capacity(n);
    let (i0, j0) = (((centre.local[0] + 500.0) / CASE) as i32, ((centre.local[1] + 500.0) / CASE) as i32);
    'anneaux: for r in 0..=RAYON_DEPLOIEMENT {
        for (di, dj) in anneau(r) {
            let (i, j) = (i0 + di, j0 + dj);
            if !(0..GRID).contains(&i) || !(0..GRID).contains(&j) {
                continue;
            }
            let local = [(i as f32 + 0.5) * CASE - 500.0, (j as f32 + 0.5) * CASE - 500.0];
            let q = Pos { tile: centre.tile, local };
            if places.iter().any(|x| x.distance(q) < ecart) {
                continue;
            }
            places.push(q);
            if places.len() == n {
                break 'anneaux;
            }
        }
    }
    while places.len() < n {
        let k = places.len() as f32;
        places.push(centre.offset([0.0, -k * CASE.max(ecart)]));
    }
    places
}

/// Le plus proche de `p` des points donnés, à moins de `rayon` m.
pub fn plus_proche<T: Copy>(points: impl IntoIterator<Item = (T, Pos)>, p: Pos, rayon: f32) -> Option<T> {
    points
        .into_iter()
        .map(|(t, q)| (t, q.distance(p)))
        .filter(|(_, d)| *d <= rayon)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta1_common::geo::TileId;

    fn centre() -> Pos {
        Pos { tile: TileId { ix: 102, iy: 6848 }, local: [-49.3, 10.2] }
    }

    #[test]
    fn soldats_en_anneaux_autour_de_la_case_du_centre() {
        let p = places(centre(), 3, ECART_FORMATION);
        // Case du centre : (225, 255), centre de case (-49, 11).
        assert_eq!(p[0].local, [-49.0, 11.0]);
        // Puis l'anneau 1 dans l'ordre du serveur, à 3 m au moins : (-1, -1) est à 2,8 m, refusé.
        assert!(p.windows(2).all(|w| w[0].distance(w[1]) >= ECART_FORMATION));
        assert_eq!(p.len(), 3);
    }

    #[test]
    fn vehicules_a_leur_ecart() {
        let p = places(centre(), 9, 12.0);
        for (k, a) in p.iter().enumerate() {
            for b in &p[k + 1..] {
                assert!(a.distance(*b) >= 12.0);
            }
        }
        // Tous à moins de 50 cases du centre.
        assert!(p.iter().all(|q| q.distance(centre()) < 50.0 * CASE * 1.5));
    }

    #[test]
    fn hors_de_la_tile_en_ligne_derriere() {
        // Au bord de la tile : les cases de la tile voisine ne comptent pas (comme au serveur).
        let bord = Pos { tile: TileId { ix: 0, iy: 0 }, local: [499.0, 499.0] };
        let p = places(bord, 2, 0.0);
        assert_eq!(p[0].local, [499.0, 499.0]);
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn le_plus_proche_dans_le_rayon() {
        let c = centre();
        let pts = [(1, c.offset([10.0, 0.0])), (2, c.offset([3.0, 0.0])), (3, c.offset([-2.0, 0.0]))];
        assert_eq!(plus_proche(pts, c, 5.0), Some(3));
        assert_eq!(plus_proche(pts, c, 1.0), None);
    }
}
