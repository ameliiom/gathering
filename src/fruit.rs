//! Fallen fruit: now and then an oak or dark oak near a player drops an apple on the grass under
//! it, as trees do. For a player with the comfort, every 20 seconds one try in three looks at a
//! few spots within 10 blocks for a grown oak leaf with open ground straight below it.
use crate::plan;
use mod_api::{Host, Identifier, ItemStack, LevelRef, PlayerRef, ServerHost};
#[allow(unused_imports)]
use mod_api::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// Ticks between tries for each player, and one try in `CHANCE` drops an apple.
const EVERY: u64 = 400;
const CHANCE: u64 = 3;
/// How far around the player, and how many spots one try looks at.
const REACH: i32 = 10;
const SPOTS: usize = 8;
/// How far above and below the player's feet a tree is looked for.
const ABOVE: i32 = 16;
const BELOW: i32 = 6;
const LEAVES: [&str; 2] = ["minecraft:oak_leaves", "minecraft:dark_oak_leaves"];

static TICKS: AtomicU64 = AtomicU64::new(0);
static SEED: AtomicU64 = AtomicU64::new(0x2545_f491_4f6c_dd1d);

fn draw() -> u64 {
    let mut x = SEED.load(Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    SEED.store(x, Ordering::Relaxed);
    x
}

/// What one block of a column is, for where an apple lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    /// A grown oak or dark oak leaf.
    Leaf,
    /// Grass, dirt and the like: where an apple may lie.
    Soil,
    Other,
}

/// Where in a column (`top` down to `bottom`) an apple from the lowest leaf of an oak lands: the
/// air cell on the soil under that leaf, with only air between. None without a leaf, or when
/// the fall ends on something else.
pub fn landing(top: i32, bottom: i32, cell: impl Fn(i32) -> Cell) -> Option<i32> {
    let leaf = (bottom..=top).rev().find(|y| cell(*y) == Cell::Leaf)?;
    // Under the lowest leaf of that canopy.
    let lowest = (bottom..=leaf).rev().take_while(|y| cell(*y) == Cell::Leaf).last()?;
    let mut y = lowest - 1;
    while y > bottom && cell(y) == Cell::Air {
        y -= 1;
    }
    (cell(y) == Cell::Soil && y + 1 < lowest).then_some(y + 1)
}

pub fn tick(host: &mut dyn ServerHost) {
    if !TICKS.fetch_add(1, Ordering::Relaxed).is_multiple_of(EVERY) {
        return;
    }
    for p in host.players().server_players() {
        let read: &dyn Host = host;
        if !crate::server::comforts(read, p).fruit || !draw().is_multiple_of(CHANCE) {
            continue;
        }
        if let Some((level, at)) = find(read, p)
            && let Some(apple) = apple(read)
            && let Err(e) = level.pop_resource(host, at, apple)
        {
            eprintln!("[gathering] a fallen apple: {e:?}");
        }
    }
}

fn apple(host: &dyn Host) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse("minecraft:apple").ok()?)?, 1)
}

/// A spot under an oak near the player where an apple would land.
fn find(host: &dyn Host, p: PlayerRef) -> Option<(LevelRef, [i32; 3])> {
    let level = p.level(host)?;
    let feet = p.entity().block_position(host)?;
    let cell = |x: i32, y: i32, z: i32| {
        let Some(state) = level.block_state(host, [x, y, z]) else { return Cell::Other };
        let name = state.block().id(host);
        if name == "minecraft:air" {
            Cell::Air
        } else if LEAVES.contains(&name.as_str()) && plan::natural_leaf(host, state) {
            Cell::Leaf
        } else if plan::block_in(host, &name, "minecraft:supports_vegetation") {
            Cell::Soil
        } else {
            Cell::Other
        }
    };
    let span = (2 * REACH + 1) as u64;
    (0..SPOTS).find_map(|_| {
        let x = feet[0] - REACH + (draw() % span) as i32;
        let z = feet[2] - REACH + (draw() % span) as i32;
        let y = landing(feet[1] + ABOVE, feet[1] - BELOW, |y| cell(x, y, z))?;
        Some((level, [x, y, z]))
    })
}

#[cfg(test)]
mod tests {
    use super::{Cell, landing};

    fn column(cells: &[(i32, Cell)]) -> impl Fn(i32) -> Cell + '_ {
        move |y| cells.iter().find(|(at, _)| *at == y).map_or(Cell::Air, |(_, c)| *c)
    }

    #[test]
    fn an_apple_lands_on_the_soil_under_the_canopy() {
        // Soil at 64, trunk-free air up to 67, leaves 68 to 70.
        let tree = [(64, Cell::Soil), (68, Cell::Leaf), (69, Cell::Leaf), (70, Cell::Leaf)];
        assert_eq!(landing(80, 60, column(&tree)), Some(65));
    }

    #[test]
    fn no_apple_without_a_leaf_onto_stone_or_straight_onto_leaves() {
        assert_eq!(landing(80, 60, column(&[(64, Cell::Soil)])), None, "no tree");
        assert_eq!(landing(80, 60, column(&[(64, Cell::Other), (68, Cell::Leaf)])), None, "a stone floor");
        assert_eq!(landing(80, 60, column(&[(64, Cell::Soil), (65, Cell::Leaf)])), None, "no room to fall");
        assert_eq!(landing(80, 60, column(&[(64, Cell::Soil), (66, Cell::Other), (68, Cell::Leaf)])), None, "a roof between");
    }
}
