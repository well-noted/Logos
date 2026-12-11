//! The `vid` extension's movies and cameras for a workspace that asks for them
//! (`workspace.video`, the app), read through the system's media framework (`logos-video`:
//! Media Foundation, on Windows). Elsewhere, or built without the `video` feature, there is no
//! host, and the extension finds no camera and no movie, as NetLogo run headless does.

use logos_engine_native::VideoHost;

/// A host for one workspace's model, or `None` where the system's media framework isn't read.
#[cfg(all(windows, feature = "video"))]
pub fn host() -> Option<Box<dyn VideoHost>> {
    use std::path::Path;

    use logos_engine_native::{MovieError, Opened, Picture, VideoSource};
    use logos_video::media::{Camera, Frame, Movie, camera_names};

    fn picture(frame: Frame, opaque: bool) -> Picture {
        Picture {
            width: frame.width,
            height: frame.height,
            rgba: frame.rgba,
            opaque,
        }
    }

    /// A movie: stopped when opened, with its frames taken with alpha, as NetLogo takes a
    /// movie's picture.
    struct MovieSource(Movie);

    impl VideoSource for MovieSource {
        fn play(&mut self) {
            self.0.play();
        }

        fn stop(&mut self) {
            self.0.stop();
        }

        fn is_playing(&self) -> bool {
            self.0.is_playing()
        }

        fn capture(&mut self) -> Result<Picture, String> {
            self.0.frame().map(|f| picture(f, false))
        }

        fn set_time(&mut self, seconds: f64) -> bool {
            self.0.set_time(seconds)
        }
    }

    /// A camera: playing when opened; stopped, it keeps the frame it had.
    struct CameraSource {
        camera: Camera,
        held: Option<Picture>,
    }

    impl VideoSource for CameraSource {
        fn play(&mut self) {
            self.held = None;
        }

        fn stop(&mut self) {
            if self.held.is_none() {
                self.held = self.camera.frame().ok().map(|f| picture(f, true));
            }
        }

        fn is_playing(&self) -> bool {
            self.held.is_none()
        }

        fn capture(&mut self) -> Result<Picture, String> {
            match &self.held {
                Some(held) => Ok(held.clone()),
                None => self.camera.frame().map(|f| picture(f, true)),
            }
        }

        fn set_time(&mut self, _: f64) -> bool {
            true
        }
    }

    struct Host;

    impl VideoHost for Host {
        fn camera_names(&mut self) -> Vec<String> {
            camera_names()
        }

        fn open_camera(&mut self, name: &str) -> Option<Box<dyn VideoSource>> {
            let camera = Camera::open(name).ok()?;
            Some(Box::new(CameraSource { camera, held: None }))
        }

        fn open_movie(&mut self, path: &Path) -> Opened {
            if !path.is_file() {
                return Ok(None);
            }
            match Movie::open(path) {
                Ok(movie) => Ok(Some(Box::new(MovieSource(movie)))),
                Err(_) => Err(MovieError::Format),
            }
        }

        // A model's code reaches the network only after the user allows it, which the
        // app can't ask for this: no movie, as NetLogo run headless finds none.
        fn open_remote(&mut self, _uri: &str) -> Opened {
            Ok(None)
        }
    }

    Some(Box::new(Host))
}

/// No media framework read here: no host.
#[cfg(not(all(windows, feature = "video")))]
pub fn host() -> Option<Box<dyn VideoHost>> {
    None
}
