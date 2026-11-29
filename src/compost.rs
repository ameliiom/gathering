//! Rotten flesh as fertiliser: right-click a crop or a sapling with rotten flesh and it grows a
//! little, a weaker bone meal for the stacks zombies leave. A crop with an age grows one stage;
//! anything else bone meal grows (a sapling, a stem) gets the game's own bone meal, whose sapling
//! step is already a chance. One rotten flesh each time, as bone meal is spent.
use crate::crops;
use mod_api::{BlockClick, BlockUpdateFlags, GameMode, Hand, Host, HostBlockStates, ItemStack, LevelRef, ServerHost};
#[allow(unused_imports)]
use mod_api::prelude::*;

const FLESH: &str = "minecraft:rotten_flesh";
/// `LevelEvent.PARTICLES_AND_SOUND_PLANT_GROWTH`: bone meal's green sparkles.
const GROWTH: i32 = 1505;

/// The next age of a crop at `age` whose ripe age is `ripe`: one stage, never past ripe.
pub fn next_age(age: u32, ripe: u32) -> Option<u32> {
    (age < ripe).then_some(age + 1)
}

/// A right-click with rotten flesh in the clicking hand: true when it fed the block.
pub fn on_server(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let read: &dyn Host = host;
    let Some(stack) = click.stack.filter(|s| s.count() > 0 && s.item().id(read) == FLESH) else { return false };
    let Some(p) = read.player(click.player) else { return false };
    if !crate::server::comforts(read, p).compost || crate::kit::sneak::held(read, p.entity()) {
        return false;
    }
    let Some(level) = p.level(read) else { return false };
    let grew = match one_stage(host, level, click.pos) {
        Some(grew) => grew,
        // Not a crop with an age: the game's own bone meal, if it grows this at all.
        None => level.bone_meal(host, click.pos),
    };
    if !grew {
        return false;
    }
    if p.game_mode(&*host) != Some(GameMode::Creative) {
        pay(host, click.hand, stack.clone());
    }
    true
}

/// A field crop one stage older, with bone meal's sparkles. None when the block is not a crop this
/// mod knows the ripe age of.
fn one_stage(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<bool> {
    let read: &dyn Host = host;
    let state = level.block_state(read, pos)?;
    let ripe: u32 = crops::crop_profile(&state.block().id(read))?.mature_age?.parse().ok()?;
    let age: u32 = level.block_property(read, pos, "age")?.parse().ok()?;
    let Some(next) = next_age(age, ripe) else { return Some(false) };
    let grown = state.with(&read.block_states(), "age", &next.to_string()).ok()?;
    let written = matches!(level.set_block(host, pos, grown, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS), Ok(true));
    if written {
        level.level_event(host, GROWTH, pos, 0);
    }
    Some(written)
}

/// One rotten flesh from the hand that clicked.
fn pay(host: &mut dyn ServerHost, hand: Hand, stack: ItemStack) {
    let Some(p) = host.players().acting_player() else { return };
    let Some(living) = host.living(p.entity()) else { return };
    if let Err(e) = living.set_hand_item(host, hand, stack.shrink(1)) {
        eprintln!("[gathering] paying the rotten flesh: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::next_age;

    #[test]
    fn one_stage_and_never_past_ripe() {
        assert_eq!(next_age(0, 7), Some(1));
        assert_eq!(next_age(6, 7), Some(7));
        assert_eq!(next_age(7, 7), None);
        assert_eq!(next_age(2, 3), Some(3), "beetroot ripens at 3");
    }
}
