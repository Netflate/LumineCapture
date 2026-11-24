use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tiny_skia::Rect;
use tokio::sync::oneshot;
use zbus::proxy::Proxy;
use zbus::{Connection, Error, interface};

const PATH: &str = "/io/github/netflate/LumineCapture/Windows";
const IFACE: &str = "io.github.netflate.LumineCapture.Windows";

struct Reporter(Mutex<Option<oneshot::Sender<String>>>);

#[interface(name = "io.github.netflate.LumineCapture.Windows")]
impl Reporter {
    fn report(&self, json: String) {
        if let Ok(mut sender) = self.0.lock()
            && let Some(sender) = sender.take()
        {
            let _ = sender.send(json);
        }
    }
}

pub fn windows(stop: &AtomicBool) -> Option<super::Found> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    match runtime.block_on(query(stop)) {
        Ok(Some(rects)) => Some(super::Found::Windows(rects)),
        Ok(None) => None,
        Err(error) => {
            log::debug!("KWin window query failed: {error}");
            None
        }
    }
}

async fn query(stop: &AtomicBool) -> zbus::Result<Option<Vec<Rect>>> {
    let (tx, mut rx) = oneshot::channel();
    let conn = zbus::connection::Builder::session()?
        .method_timeout(Duration::from_secs(1))
        .build()
        .await?;
    conn.object_server()
        .at(PATH, Reporter(Mutex::new(Some(tx))))
        .await?;
    let service = conn
        .unique_name()
        .ok_or_else(|| Error::Failure("no unique name".into()))?
        .to_string();
    let pid = std::process::id();
    let plugin = format!("lumine-capture-windows-{pid}");
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| Error::Failure("XDG_RUNTIME_DIR is not set".into()))?;
    let path = PathBuf::from(runtime_dir).join(format!("{plugin}.js"));
    let script = format!(
        r#"const me = {pid};
const desk = workspace.currentDesktop;
const act = workspace.currentActivity;
const out = [];
const list = workspace.stackingOrder;
for (let i = list.length - 1; i >= 0; i--) {{
    const w = list[i];
    if (!w || w.deleted || w.minimized || w.hidden || w.specialWindow || w.pid === me) continue;
    if (!w.onAllDesktops && !(w.desktops || []).includes(desk)) continue;
    const acts = w.activities || [];
    if (acts.length > 0 && !acts.includes(act)) continue;
    const g = w.frameGeometry;
    if (g.width < 2 || g.height < 2) continue;
    out.push([g.x, g.y, g.width, g.height]);
}}
callDBus("{service}", "{PATH}", "{IFACE}", "Report", JSON.stringify(out));
"#
    );
    fs::write(&path, script).map_err(|error| Error::Failure(error.to_string()))?;
    let ran = run_script(&conn, &path, &plugin).await;
    let reply = if ran.is_ok() {
        wait(&mut rx, stop).await
    } else {
        None
    };
    unload(&conn, &plugin).await;
    let _ = fs::remove_file(&path);
    ran?;
    match reply {
        Some(json) => match serde_json::from_str::<Vec<[f32; 4]>>(&json) {
            Ok(rects) => Ok(Some(
                rects
                    .into_iter()
                    .filter_map(|[x, y, w, h]| Rect::from_xywh(x, y, w, h))
                    .collect(),
            )),
            Err(error) => {
                log::debug!("KWin windows response was invalid: {error}");
                Ok(None)
            }
        },
        None => Ok(None),
    }
}

async fn scripting(conn: &Connection) -> zbus::Result<Proxy<'_>> {
    Proxy::new(conn, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await
}

async fn run_script(conn: &Connection, path: &Path, plugin: &str) -> zbus::Result<()> {
    let scripting = scripting(conn).await?;
    let _ = scripting.call_method("unloadScript", &(plugin,)).await;
    let id: i32 = scripting
        .call("loadScript", &(path.to_string_lossy().as_ref(), plugin))
        .await?;
    let script = Proxy::new(
        conn,
        "org.kde.KWin",
        format!("/Scripting/Script{id}"),
        "org.kde.kwin.Script",
    )
    .await?;
    script.call_method("run", &()).await?;
    Ok(())
}

async fn unload(conn: &Connection, plugin: &str) {
    if let Ok(scripting) = scripting(conn).await {
        let _ = scripting.call_method("unloadScript", &(plugin,)).await;
    }
}

async fn wait(rx: &mut oneshot::Receiver<String>, stop: &AtomicBool) -> Option<String> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        if stop.load(Ordering::Relaxed) || Instant::now() >= deadline {
            return None;
        }
        tokio::select! {
            reply = &mut *rx => return reply.ok(),
            _ = tokio::time::sleep(Duration::from_millis(20)) => {}
        }
    }
}
