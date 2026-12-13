#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use accounts::User;
use rt::cred::Cred;
use rt::fs::{Error, KIND_FILE, Result, Stat};
use rt::println;
use rt::scheme::{Handles, Scheme, Server, caller};

rt::entry!(main);

const FAILURE_DELAY_MS: u64 = 800;

struct Open {
    reply: Vec<u8>,
    pos: usize,
}

#[derive(Default)]
struct Auth {
    handles: Handles<Open>,
}

fn known(name: &str) -> Result<User> {
    accounts::user(name).ok_or(Error::Denied)
}

fn password_ok(user: &User, password: &str) -> Result<()> {
    if accounts::verify(&user.name, password) {
        Ok(())
    } else {
        rt::time::sleep_ms(FAILURE_DELAY_MS);
        Err(Error::Denied)
    }
}

fn caller_user(c: &Cred) -> Result<User> {
    accounts::user_by_uid(c.uid).ok_or(Error::Denied)
}

/// The caller, when it is root or a member of wheel who knows their password.
fn administrator(c: &Cred, password: &str) -> Result<User> {
    let me = caller_user(c)?;
    if !c.is_root() {
        if !me.is_admin() {
            println!("[authd] {} nie jest w grupie {}", me.name, accounts::ADMIN_GROUP);
            return Err(Error::Denied);
        }
        password_ok(&me, password)?;
    }
    Ok(me)
}

impl Auth {
    fn handle(&mut self, request: &str) -> Result<()> {
        let (pid, c) = caller();
        let fields: Vec<&str> = request.split('\n').collect();
        match fields[..] {
            ["become", name, password] => {
                let target = known(name)?;
                if !c.is_root() {
                    password_ok(&target, password)?;
                }
                println!("[authd] pid {pid}: uid {} -> {}", c.uid, target.name);
                rt::cred::set(pid, &target.cred())
            }
            ["sudo", password] => {
                let me = administrator(&c, password)?;
                println!("[authd] pid {pid}: sudo przez {}", me.name);
                let root = accounts::user_by_uid(0).map(|u| u.cred()).unwrap_or_default();
                rt::cred::set(pid, &root)
            }
            ["passwd", name, old, new] => {
                let target = known(name)?;
                if !c.is_root() {
                    if c.uid != target.uid {
                        return Err(Error::Denied);
                    }
                    password_ok(&target, old)?;
                }
                if new.is_empty() {
                    return Err(Error::Invalid);
                }
                accounts::set_password(&target.name, new)
            }
            ["check", name, password] => {
                let target = known(name)?;
                if !c.is_root() && c.uid != target.uid {
                    return Err(Error::Denied);
                }
                password_ok(&target, password)
            }
            ["useradd", password, name, full_name, new_password, admin] => {
                let me = administrator(&c, password)?;
                if new_password.is_empty() {
                    return Err(Error::Invalid);
                }
                let new = accounts::NewUser { name, full_name, password: new_password, admin: admin == "1" };
                accounts::add_user(&new)?;
                println!("[authd] {} dodał użytkownika {name}", me.name);
                Ok(())
            }
            ["userdel", password, name] => {
                let me = administrator(&c, password)?;
                if me.name == name {
                    return Err(Error::Busy);
                }
                accounts::remove_user(name, true)?;
                println!("[authd] {} usunął użytkownika {name}", me.name);
                Ok(())
            }
            ["setadmin", password, name, admin] => {
                let me = administrator(&c, password)?;
                if me.name == name && admin != "1" {
                    return Err(Error::Busy);
                }
                accounts::set_admin(name, admin == "1")
            }
            ["setpass", password, name, new_password] => {
                administrator(&c, password)?;
                known(name)?;
                if new_password.is_empty() {
                    return Err(Error::Invalid);
                }
                accounts::set_password(name, new_password)
            }
            ["lang", password, code] => {
                administrator(&c, password)?;
                let lang = rt::i18n::Lang::from_code(code).ok_or(Error::Invalid)?;
                rt::i18n::set_system_lang(lang)
            }
            _ => Err(Error::Invalid),
        }
    }
}

impl Scheme for Auth {
    fn open(&mut self, _path: &str, _flags: usize, _pid: usize) -> Result<usize> {
        Ok(self.handles.insert(Open { reply: Vec::new(), pos: 0 }))
    }

    fn write(&mut self, id: usize, data: &[u8]) -> Result<usize> {
        self.handles.get(id)?;
        let request = String::from_utf8(data.to_vec()).map_err(|_| Error::Invalid)?;
        self.handle(&request)?;
        self.handles.get(id)?.reply = b"ok\n".to_vec();
        Ok(data.len())
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        let n = buf.len().min(h.reply.len() - h.pos);
        buf[..n].copy_from_slice(&h.reply[h.pos..h.pos + n]);
        h.pos += n;
        Ok(n)
    }

    fn close(&mut self, id: usize) -> Result<()> {
        self.handles.remove(id).map(|_| ())
    }

    fn fstat(&mut self, _id: usize) -> Result<Stat> {
        Ok(Stat { kind: KIND_FILE, mode: 0o666, nlink: 1, ..Stat::default() })
    }
}

fn main() {
    let mut server = Server::default();
    if let Err(e) = server.register("auth") {
        println!("[authd] nie można utworzyć schematu auth: {}", e.message());
        return;
    }
    let mut auth = Auth::default();
    server.serve(&mut [("auth", &mut auth)]);
}
