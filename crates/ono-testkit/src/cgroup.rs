//! The control-group paths container attribution is held to (#334, ADR-1443).
//!
//! Two readers name a process's container from its control-group path: the Linux process provider
//! when it fills a record's `container`, and the spatial bridge when a record leaves it empty.
//! Neither crate depends on the other, so each carries the rule, and both are tested against this
//! one table: a path the provider attributes and the bridge does not, or the other way round, is
//! a container membership somebody could forge through the reader that is looser.

/// The container id every case is about: sixty-four lowercase hex digits, an engine's full id.
pub const CONTAINER_ID: &str = "4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c";

/// Each control-group path with the container it names: [`CONTAINER_ID`] where an engine put the
/// process, `None` where the path only resembles an engine's — including every engine shape below
/// a user's delegation (`user@<uid>.service`), where the user names the control groups.
#[must_use]
pub fn container_attribution_cases() -> Vec<(String, Option<&'static str>)> {
    let id = CONTAINER_ID;
    let named = [
        format!("/system.slice/docker-{id}.scope"),
        format!("/machine.slice/libpod-{id}.scope/container"),
        format!("/system.slice/crio-{id}.scope"),
        format!("/docker/{id}"),
        format!("/libpod_parent/libpod-{id}"),
        format!("/kubepods/burstable/pod1a2b-3c4d/{id}"),
        format!(
            "/kubepods.slice/kubepods-burstable.slice/kubepods-burstable-pod1a2b.slice/cri-containerd-{id}.scope"
        ),
        // A user session inside a container: the engine's scope is above the delegation.
        format!(
            "/system.slice/docker-{id}.scope/user.slice/user-1000.slice/user@1000.service/app.slice"
        ),
    ];
    let delegated = "/user.slice/user-1000.slice/user@1000.service";
    let unnamed = [
        // The three shapes anybody with a delegated subtree can create.
        format!("{delegated}/app.slice/{id}"),
        format!("{delegated}/x-{id}.scope"),
        format!("{delegated}/pod1/{id}"),
        // An engine's own shapes, below a user's delegation: the user named them.
        format!("{delegated}/app.slice/docker-{id}.scope"),
        format!("{delegated}/user.slice/libpod-{id}.scope/container"),
        format!("{delegated}/docker/{id}"),
        format!("/user.slice/user-1001.slice/user@1001.service/kubepods/burstable/pod1/{id}"),
        // Sixty-four hex digits outside an engine's shape, and sixty-five inside one.
        format!("/system.slice/{id}"),
        format!("/system.slice/app-{id}.scope"),
        format!("/system.slice/docker-{id}0.scope"),
    ];
    named
        .into_iter()
        .map(|path| (path, Some(id)))
        .chain(unnamed.into_iter().map(|path| (path, None)))
        .collect()
}
