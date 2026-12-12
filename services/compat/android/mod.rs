//! Android application service for immutable, signed v2 packages.
//! The direct engine and adapted engine have one verified input and policy.
#![forbid(unsafe_code)]
use super::{
    Cpu, Digest, Error, Origin, Result, Text,
    archive::Archive,
    bridge::{Preference, Release, Route},
    cpu::elf::{Format, Image},
    dex::File,
    digest,
    manifest::Manifest,
    resources::Bundle,
    session, view,
};

pub mod api;
pub mod bind;
use bind::Bindings;

pub struct Program<'a> {
    source: &'a [u8],
    release: Release,
    manifest: Manifest,
    dex: File<'a>,
    library: Option<Image<'a>>,
    links: Bindings,
    resources: Option<Bundle>,
}
fn library_path(path: &str) -> Result<(&str, &str)> {
    let (abi, name) = path
        .strip_prefix("lib/")
        .and_then(|s| s.split_once('/'))
        .ok_or(Error::Format)?;
    let stem = name
        .strip_prefix("lib")
        .and_then(|n| n.strip_suffix(".so"))
        .ok_or(Error::Format)?;
    if !matches!(abi, "arm64-v8a" | "x86_64")
        || stem.is_empty()
        || stem.len() > 64
        || !stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(Error::Unsupported);
    }
    Ok((abi, name))
}

impl<'a> Program<'a> {
    pub fn admit(
        source: &'a [u8],
        pin: &Digest,
        cpu: Cpu,
        dex_out: &'a mut [u8],
        scratch: &'a mut [u8],
    ) -> Result<Self> {
        let archive = Archive::open(source, pin, scratch)?;
        let manifest = Manifest::parse(archive.extract("AndroidManifest.xml", scratch)?)?;
        if manifest.label.as_str().trim().is_empty() || !view::legible(manifest.label.as_str()) {
            return Err(Error::Format);
        }
        let release = Release {
            origin: Origin::Android,
            issuer: archive.publisher(),
            cpu,
            version: manifest.version,
            name: Text::new(manifest.package.as_str())?,
            request: manifest.request,
            source: digest(&[source]),
        };
        release.validate()?;
        let mut chosen = None;
        let mut alternate = None;
        let mut expected = None;
        for path in archive.paths() {
            match path {
                "AndroidManifest.xml" | "classes.dex" | "resources.arsc" => (),
                s if s.starts_with("res/") => (),
                s if s.starts_with("lib/") => {
                    let (platform, name) = library_path(s)?;
                    if expected.replace(name).is_some_and(|n| n != name) {
                        return Err(Error::Unsupported);
                    }
                    let target = if platform == cpu.abi() {
                        &mut chosen
                    } else {
                        &mut alternate
                    };
                    if target.replace(s).is_some() {
                        return Err(Error::Format);
                    }
                }
                s if s.starts_with("assets/") && !s.ends_with(".dex") && !s.ends_with(".so") => (),
                _ => return Err(Error::Unsupported),
            }
        }
        let resources = Bundle::decode(&archive, &manifest, scratch)?;
        let dex = File::parse(archive.extract("classes.dex", dex_out)?)?;
        // Verify the unselected ABI before reusing extraction scratch
        // for the live image. Dormant code gets no weaker admission.
        if let Some(path) = alternate {
            let other = match cpu {
                Cpu::Arm64 => Cpu::X64,
                Cpu::X64 => Cpu::Arm64,
            };
            let lib = Image::parse(archive.extract(path, scratch)?, other, Format::Library)?;
            if lib.soname() != expected {
                return Err(Error::Format);
            }
            Bindings::verify(&dex, &manifest, Some(&lib))?;
        }
        let library = if let Some(path) = chosen {
            let lib = Image::parse(archive.extract(path, scratch)?, cpu, Format::Library)?;
            if lib.soname() != expected {
                return Err(Error::Format);
            }
            Some(lib)
        } else if expected.is_some() {
            return Err(Error::Unsupported);
        } else {
            None
        };
        let mut links = Bindings::verify(&dex, &manifest, library.as_ref())?;
        if let Some(bundle) = resources.as_ref() {
            if bundle.requires_original() {
                links.unsupported = Some(super::bridge::Unsupported::ProgressIndicator);
            }
            bundle.link(&dex)?;
        } else if links.requires_table() {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            source,
            release,
            manifest,
            dex,
            library,
            links,
            resources,
        })
    }
    pub fn original(&self) -> &[u8] {
        self.source
    }
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub fn code(&self) -> &File<'_> {
        &self.dex
    }
    pub fn library(&self) -> Option<&Image<'_>> {
        self.library.as_ref()
    }
    pub fn resources(&self) -> Option<&Bundle> {
        self.resources.as_ref()
    }
    pub fn release(&self) -> Release {
        self.release
    }
    pub fn route(&self, pref: Preference) -> Result<Route> {
        session::choose(false, true, pref, self.links.unsupported)
    }
}

mod array;
mod heap;
mod navigation;
pub use navigation::Timeline;
mod plan;
mod preferences;
pub use plan::Plan;

mod execute;
mod framework;
mod inflation;
mod numeric;
mod permissions;
mod run;
pub use run::{Activity, Costs, Limits};

impl<'a> Program<'a> {
    pub fn start<'b>(
        &'b self,
        pref: Preference,
        bridge: &'b mut dyn super::bridge::Bridge,
        native: &'b mut [u8],
        plan: &'b mut Plan,
        limits: Limits,
    ) -> Result<Activity<'b>> {
        self.start_in(
            pref,
            bridge,
            native,
            plan,
            limits,
            view::Orientation::Portrait,
        )
    }
    pub fn start_in<'b>(
        &'b self,
        pref: Preference,
        bridge: &'b mut dyn super::bridge::Bridge,
        native: &'b mut [u8],
        plan: &'b mut Plan,
        limits: Limits,
        orientation: view::Orientation,
    ) -> Result<Activity<'b>> {
        Activity::start(self, pref, bridge, native, plan, limits, orientation)
    }
}
