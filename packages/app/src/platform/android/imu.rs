//! The phone's accelerometer.

use std::time::Duration;

use async_stream::stream;
use futures::stream::BoxStream;
use serde::Deserialize;
use traced_core::imu::ImuSample;
use tracing::{info, warn};

use super::{
    plugin::{Arg, Plugin},
    wire::SampleDto,
};

const DRAIN_EVERY: Duration = Duration::from_millis(100);

#[derive(Deserialize)]
struct Started {
    session: i32,
    fused: bool,
}

/// The accelerometer.
pub struct DeviceImu;

impl DeviceImu {
    pub fn new() -> Option<Self> {
        Some(Self)
    }

    /// Samples until dropped; empty if the phone has no accelerometer.
    pub fn stream(&self) -> BoxStream<'static, ImuSample> {
        Box::pin(stream! {
            let started: Started = match Plugin::Imu.call("start", &[]) {
                Ok(s) => s,
                Err(e) => {
                    warn!("no accelerometer: {}", e.detail);
                    return;
                }
            };
            info!("IMU started, fused: {}", started.fused);
            let _stop = Stop(started.session);
            loop {
                tokio::time::sleep(DRAIN_EVERY).await;
                match Plugin::Imu.call::<Vec<SampleDto>>("drain", &[]) {
                    Ok(samples) => for sample in samples {
                        yield sample.into();
                    },
                    Err(e) => warn!("IMU drain: {}", e.detail),
                }
            }
        })
    }
}

/// Stops its session when the stream ends or is dropped.
struct Stop(i32);

impl Drop for Stop {
    fn drop(&mut self) {
        if let Err(e) = Plugin::Imu.call::<()>("stop", &[Arg::Int(self.0)]) {
            warn!("IMU stop: {}", e.detail);
        }
    }
}
