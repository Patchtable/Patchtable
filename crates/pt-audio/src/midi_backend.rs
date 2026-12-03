//! MIDI replacement for Android: `midir` has no driver there. This module has the same names and signatures as the part of
//! `midir` that Patchtable uses (input, output, ports, connection), but always reports "not available" on `new`.
//! The device list and the MIDI settings therefore show an empty list, and all callers continue without special cases.
//! USB/Bluetooth MIDI via `android.media.midi` is planned as a later extension (see docs/ANDROID.md).
//!
//! Built only with `cfg(target_os = "android")`; on the desktop `midir` itself remains in use.
#![cfg(target_os = "android")]
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ignore { None, Sysex, Time, SysexAndTime, ActiveSense, SysexAndActiveSense, TimeAndActiveSense, All }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitError;
impl fmt::Display for InitError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("MIDI wird auf Android noch nicht unterstützt") } }
impl std::error::Error for InitError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortInfoError;
impl fmt::Display for PortInfoError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("Port nicht verfügbar") } }
impl std::error::Error for PortInfoError {}

#[derive(Debug)]
pub struct ConnectError<T> { _p: std::marker::PhantomData<T> }
impl<T> fmt::Display for ConnectError<T> { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("keine Verbindung möglich") } }
impl<T: fmt::Debug> std::error::Error for ConnectError<T> {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendError;
impl fmt::Display for SendError { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("Senden nicht möglich") } }
impl std::error::Error for SendError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiInputPort;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiOutputPort;

#[derive(Debug)]
pub struct MidiInput { _p: () }
#[derive(Debug)]
pub struct MidiOutput { _p: () }
pub struct MidiInputConnection<T> { _p: std::marker::PhantomData<T> }
pub struct MidiOutputConnection { _p: () }

impl MidiInput {
    pub fn new(_client_name: &str) -> Result<Self, InitError> { Err(InitError) }
    pub fn ignore(&mut self, _flags: Ignore) {}
    pub fn ports(&self) -> Vec<MidiInputPort> { Vec::new() }
    pub fn port_name(&self, _port: &MidiInputPort) -> Result<String, PortInfoError> { Err(PortInfoError) }
    pub fn connect<F, T: Send>(self, _port: &MidiInputPort, _port_name: &str, _callback: F, _data: T) -> Result<MidiInputConnection<T>, ConnectError<MidiInput>>
    where F: FnMut(u64, &[u8], &mut T) + Send + 'static {
        Err(ConnectError { _p: std::marker::PhantomData })
    }
}
impl MidiOutput {
    pub fn new(_client_name: &str) -> Result<Self, InitError> { Err(InitError) }
    pub fn ports(&self) -> Vec<MidiOutputPort> { Vec::new() }
    pub fn port_name(&self, _port: &MidiOutputPort) -> Result<String, PortInfoError> { Err(PortInfoError) }
    pub fn connect(self, _port: &MidiOutputPort, _port_name: &str) -> Result<MidiOutputConnection, ConnectError<MidiOutput>> { Err(ConnectError { _p: std::marker::PhantomData }) }
}
impl MidiOutputConnection {
    pub fn send(&mut self, _message: &[u8]) -> Result<(), SendError> { Err(SendError) }
    pub fn close(self) -> MidiOutput { MidiOutput { _p: () } }
}
