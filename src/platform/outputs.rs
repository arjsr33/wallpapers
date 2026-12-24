//! Read the compositor's logical output geometry once per rotation.
//! Logical positions account for scaling and rotation. Stop listening after
//! the round trip so no background process is required.
use super::Screen;
use anyhow::{Result, ensure};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output::WlOutput, wl_registry},
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1,
    zxdg_output_v1::{Event, ZxdgOutputV1},
};

#[derive(Default)]
struct Output {
    name: Option<String>,
    position: Option<(i32, i32)>,
    size: Option<(i32, i32)>,
}
#[derive(Default)]
struct Layout {
    outputs: Vec<Output>,
    changed: bool,
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Layout {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        state.changed = true;
    }
}
delegate_noop!(Layout: ignore WlOutput);
delegate_noop!(Layout: ignore ZxdgOutputManagerV1);
impl Dispatch<ZxdgOutputV1, usize> for Layout {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output = &mut state.outputs[*index];
        match event {
            Event::Name { name } => output.name = Some(name),
            Event::LogicalPosition { x, y } => output.position = Some((x, y)),
            Event::LogicalSize { width, height } => output.size = Some((width, height)),
            _ => {}
        }
    }
}

fn screens(layout: Layout) -> Result<Vec<Screen>> {
    ensure!(
        !layout.changed,
        "Display layout changed while reading outputs"
    );
    let mut result = vec![];
    for output in layout.outputs {
        let (Some((x, y)), Some((w, h))) = (output.position, output.size) else {
            anyhow::bail!("Missing Wayland output geometry");
        };
        if w > 0 && h > 0 {
            result.push(Screen {
                connector: output.name,
                x,
                y,
                width: w as u32,
                height: h as u32,
            });
        }
    }
    // Mirrored outputs share a logical surface.
    result.sort_by_key(|s| (s.x, s.y, s.width, s.height));
    result.dedup_by_key(|s| (s.x, s.y, s.width, s.height));
    ensure!(!result.is_empty(), "No active Wayland outputs");
    Ok(result)
}

pub(super) fn query() -> Result<Vec<Screen>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Layout>(&connection)?;
    let handle = queue.handle();
    let manager: ZxdgOutputManagerV1 = globals.bind(&handle, 1..=3, ())?;
    let mut layout = Layout::default();
    for g in globals.contents().clone_list() {
        if g.interface == "wl_output" {
            let wl: WlOutput = globals
                .registry()
                .bind(g.name, g.version.min(4), &handle, ());
            manager.get_xdg_output(&wl, &handle, layout.outputs.len());
            layout.outputs.push(Output::default());
        }
    }
    queue.roundtrip(&mut layout)?;
    screens(layout)
}

#[cfg(test)]
#[test]
fn combines_logical_outputs_and_collapses_mirrors() {
    let out = |x, w, h| Output {
        name: None,
        position: Some((x, 0)),
        size: Some((w, h)),
    };
    let s = screens(Layout {
        outputs: vec![
            out(0, 1920, 1080),
            out(-1280, 1280, 1024),
            out(0, 1920, 1080),
        ],
        changed: false,
    })
    .unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!((s[0].x, s[1].width), (-1280, 1920));
    assert!(
        screens(Layout {
            outputs: vec![Output::default()],
            changed: false
        })
        .is_err()
    );
}
