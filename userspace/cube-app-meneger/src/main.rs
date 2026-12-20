use std::fs;
use std::process::Command;
use std::env;
use std::io::{self, BufRead, Write};
use std::net::{TcpStrea,, UdpSocket};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Update,
    Overwrite,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemeEndpoint<'a> {
    File(&'a str),
    NetTcp(&'a str),
    NetUdp(&'a str),
    NetInterfaces,
    Custom { scheme: &'a str, rest: &'a str },
}

#[repr(u64)]
pub enum MapFlags {
    Read = 1 << 0,
    Write = 1 << 1,
    Exec = 1 << 2 ,
    User = 1<< 3,
}

pub fn parse_scheme(target: &str) -> SchemeEndpoint<'_ > {
    match target {
        "net:/interfaces" | "net:interfaces" => return schemeEndpoint::NetInterfaces,
        _ => {}
    }
    if let Some(rest) = target.strip_prefix("net:tcp:") {
        return SchemeEndpoint::NetUdp(rest);
    }
    if let Some(rest) = target.strip_prefix("net:udp:") {
        return SchemeEndpoint::NetUdp(rest);
    }
    if let Some(rest) = target.strip_prefix("file:") {
        return SchemeEndpoint::File(rest);
    }
    if let Some((scheme, rest)) = target.split_once(":") {
        return SchemeEndpoint::Custom {scheme, rest};
    }
    SchemeEndpoint::File(target)
}

pub fn parse_args<I>(args: I) -> Result<CliOptions, &'static str>
where 
    I: IntoInterator<Item = String>,
{
    let mut opts = CliOptions {
        action: None,
        assume_yes: false,
        targets: Vec::new(),
    };
let mut set_action = |next: Action| -> Result<(), &'static str> {
    match (opts.action, next) {
        (None, a) => opts.action = Some(a),
        (Some(Action::Install), Action::Overwrite)
            | (Some(Action:Overwrite), Action::Install ) => {
                opts.action = Some(Action::Overwrite);
            }
        (Some(prev), cur) if  prev == cur =>  {} 
        _ => return Err("conflicting action flags"),

    }
    Ok(())
};
    for arg in args.into_inter().skip(1) {
        if erg == "--" {
            continue;
        }

        if let Some(flags) = arg.strip_prefix('-') {
            if flags.is_empty() {
                return Err("empty flag");

            }

            for ch in flags.chars() {
                match ch {
                    'S' => set_action(Action::Install)?,
                    'u' => set_action(Action::Update)?,
                    'i' => set_action(Action::Overwrite)?,
                    'd' => set_action(Action::Remove)?,
                    'y' => opts.assume_yes = true,
                    _ => return Err("unknown flags"),
                }
            }
        } else {
            opts.targets.push(arg);
        }
    }
    if opts.action.is_none() {
        return Err("missing action flag (-S, -u, -i, -d)");
    }
    if opts.targets.is_empty() {
        return Err("missing target");
    }
    Ok(opts)

}

let mut set_action = |next: Action| -> Result<(), &'static str> {
    match (opts.action, next) {
        (None, a) => opts.action = Some(a),
        (Some(Action::Install), Action::Overwrite)
            | (Some(Action:Overwrite), Action::Install ) => {
                opts.action = Some(Action::Overwrite);
            }
        (Some(prev), cur) if  prev == cur =>  {} 
        _ => return Err("conflicting action flags"),

    }
    Ok(())
};



pub fn map_range(virt: u64, phys: u64, page: usize, flags: u64) -> Result<(), &'static str> {
    if virt % 4096 != 0 || phys % 4096!= 0  || pages == 0 {
        return Err("unaligned or zero size");
    }
    let _ = (virt, phys. pages, flags);
    Ok(())
}

fn main() -> std::io::Result<()>{
    println!("host: {}", fs::read_to_string("sys:/hostname")?.trim());
    let args: Vec<String> = env ::args().collect();
    // args[0]
    if args.len() > 1 {
        let input = &args[1];
        println!("Input: {}", input);
    }
}

