//! This desk using another desk's workspaces: when the two are brought in step.

use super::*;

/// `workspace.follow_desk`: this desk, which has none, uses the workspaces of desk `from`, or with
/// none named keeps the ones it has as its own. No window moves.
pub(in crate::app) fn follow_desk(app: &mut App, from: Option<&str>) -> Reply {
    let here = app.sig.clone();
    let ids = match from {
        Some(from) => app.following.follow(&mut app.cfg, &here, from, workspace::new_id).map_err(|e| {
            let code = if e == workspace::FollowError::NoSource { api::NOT_FOUND } else { api::REFUSED };
            RpcError::new(code, e.message())
        })?,
        None if app.following.stop(&mut app.cfg, &here) => {
            desk_workspaces(app).into_iter().map(|w| w.id).collect::<Vec<_>>()
        }
        None => return refused("This desk doesn't use the workspaces of another desk"),
    };
    log::info!("workspaces: this desk {} another desk's", if from.is_some() { "uses" } else { "no longer uses" });
    persist(app);
    // Shared shortcuts act on this desk.
    apply_hotkeys(app);
    sync_live(app);
    publish(app);
    Ok(json!({ "ids": ids }))
}

/// This desk takes over what changed on the desk it follows, after a start, on another desk and
/// when the whole config was read again. It comes before the first save, which is what sends this
/// desk's list the other way. Returns whether the config changed.
pub(in crate::app) fn pull_followed(app: &mut App) -> bool {
    let here = app.sig.clone();
    let changed = app.following.pull(&mut app.cfg, &here, workspace::new_id);
    if changed {
        log::info!("workspaces: taken over from the desk this one follows");
    }
    changed
}
