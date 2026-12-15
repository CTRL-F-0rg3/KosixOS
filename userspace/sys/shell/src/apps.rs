use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use sys_widgets::app::App;

pub const APPS_DIR: &str = "/usr/share/apps";

const FALLBACK_ENV: [&str; 4] = ["PATH=/bin:/usr/bin", "LANG=pl_PL.UTF-8", "TERM=xterm-256color", "HOME=/"];

/// Programs started from the desktop inherit the session's environment
/// (user, home directory) that the login manager set up.
fn session_env() -> Vec<String> {
    let env = rt::env::block();
    if env.iter().any(|e| e.starts_with("HOME=")) { env } else { FALLBACK_ENV.iter().map(|e| String::from(*e)).collect() }
}

fn pins_path() -> Option<String> {
    rt::env::var("HOME").filter(|h| !h.is_empty() && *h != "/").map(|h| format!("{h}/.config/kosix/dock"))
}

/// Per-user dock overrides, one `+id` or `-id` per line.
pub fn user_pins() -> Vec<(String, bool)> {
    let text = pins_path().and_then(|p| rt::fs::read_to_string(&p).ok()).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            l.strip_prefix('+').map(|id| (String::from(id), true)).or_else(|| l.strip_prefix('-').map(|id| (String::from(id), false)))
        })
        .collect()
}

pub fn set_user_pin(id: &str, pinned: bool) -> Result<(), rt::fs::Error> {
    let path = pins_path().ok_or(rt::fs::Error::NotFound)?;
    let mut pins: Vec<(String, bool)> = user_pins().into_iter().filter(|(i, _)| i != id).collect();
    pins.push((String::from(id), pinned));
    if let Some(dir) = path.rsplit_once('/').map(|(d, _)| d) {
        let parent = dir.rsplit_once('/').map_or(dir, |(p, _)| p);
        let _ = rt::fs::mkdir(parent);
        let _ = rt::fs::mkdir(dir);
    }
    let text: String = pins.iter().map(|(i, on)| format!("{}{i}\n", if *on { '+' } else { '-' })).collect();
    rt::fs::write(&path, text.as_bytes())
}

pub struct Catalog {
    pub apps: Vec<App>,
}

impl Catalog {
    pub fn load(dir: &str) -> Catalog {
        let mut apps: Vec<App> = rt::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .into_iter()
                    .filter_map(|e| {
                        let id = e.name.strip_suffix(".app")?;
                        let text = rt::fs::read_to_string(&format!("{dir}/{}", e.name)).ok()?;
                        App::parse(id, &text)
                    })
                    .filter(|app| rt::fs::exists(&app.exec))
                    .collect()
            })
            .unwrap_or_default();
        apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        for (id, pinned) in user_pins() {
            if let Some(app) = apps.iter_mut().find(|a| a.id == id) {
                app.pinned = pinned;
            }
        }
        Catalog { apps }
    }

    pub fn pinned(&self) -> Vec<App> {
        self.apps.iter().filter(|a| a.pinned).cloned().collect()
    }

    pub fn find(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }

    pub fn search(&self, query: &str) -> Vec<&App> {
        let q = query.trim().to_lowercase();
        let mut hits: Vec<(usize, &App)> = self
            .apps
            .iter()
            .filter_map(|a| {
                let name = a.name.to_lowercase();
                if q.is_empty() {
                    Some((1, a))
                } else if name.starts_with(&q) {
                    Some((0, a))
                } else if name.contains(&q) || a.id.contains(&q) {
                    Some((1, a))
                } else {
                    None
                }
            })
            .collect();
        hits.sort_by_key(|(rank, _)| *rank);
        hits.into_iter().map(|(_, a)| a).collect()
    }
}

#[derive(Default)]
pub struct Launcher {
    running: BTreeMap<u64, String>,
}

#[derive(Debug)]
pub enum LaunchError {
    NotFound,
    Spawn(rt::fs::Error),
}

fn spawn_path(path: &str, args: &[&str]) -> Result<usize, LaunchError> {
    let image = rt::fs::read(path).map_err(|_| LaunchError::NotFound)?;
    let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 2);
    let target = match rt::proc::interpreter(&image) {
        Some(loader) => {
            argv.push(loader);
            loader
        }
        None => path,
    };
    argv.push(path);
    argv.extend_from_slice(args);
    if target != path {
        let loader = rt::fs::read(target).map_err(|_| LaunchError::NotFound)?;
        let env = session_env();
        let env: Vec<&str> = env.iter().map(String::as_str).collect();
        return rt::proc::spawn(&loader, &argv, &env, None).map_err(LaunchError::Spawn);
    }
    let env = session_env();
    let env: Vec<&str> = env.iter().map(String::as_str).collect();
    rt::proc::spawn(&image, &argv, &env, None).map_err(LaunchError::Spawn)
}

impl Launcher {
    pub fn launch(&mut self, app: &App) -> Result<u64, LaunchError> {
        let args: Vec<&str> = app.args.iter().map(String::as_str).collect();
        let pid = spawn_path(&app.exec, &args)? as u64;
        self.running.insert(pid, app.id.clone());
        Ok(pid)
    }

    pub fn run(&mut self, path: &str, args: &[&str]) -> Result<u64, LaunchError> {
        Ok(spawn_path(path, args)? as u64)
    }

    pub fn app_of(&self, pid: u64) -> Option<String> {
        self.running.get(&pid).cloned()
    }

    pub fn identify(&mut self, pids: &[u64], catalog: &Catalog) {
        if pids.iter().all(|p| self.running.contains_key(p)) {
            return;
        }
        for p in rt::dev::processes() {
            let pid = p.pid as u64;
            if !pids.contains(&pid) || self.running.contains_key(&pid) {
                continue;
            }
            let name = p.name();
            if let Some(app) = catalog.apps.iter().find(|a| a.exec.rsplit('/').next() == Some(name)) {
                self.running.insert(pid, app.id.clone());
            }
        }
    }

    pub fn reap(&mut self) -> Vec<(u64, i32)> {
        let mut done = Vec::new();
        while let Ok(Some(exit)) = rt::proc::wait(None, true) {
            self.running.remove(&(exit.pid as u64));
            done.push((exit.pid as u64, exit.code));
        }
        done
    }
}
