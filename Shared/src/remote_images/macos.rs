#![allow(non_snake_case)]

use std::{
    io::Cursor,
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

use eframe::egui;
use foundation_blocks::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSString,
    NSURL, NSURLRequest, NSURLRequestCachePolicy, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask,
    NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};
use image::{DynamicImage, ImageReader};
use objc2_blocks::rc::Retained;
use objc2_blocks::runtime::ProtocolObject;
use objc2_blocks::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability};

use super::MAX_DOWNLOAD;
use crate::assets;

struct RequestState {
    bytes: Mutex<Option<Vec<u8>>>,
    result: mpsc::SyncSender<Option<DynamicImage>>,
    ctx: egui::Context,
}

declare_class!(
    struct ImageDelegate;

    // URLSession calls the delegate on a background queue. All Rust ivars can be shared.
    unsafe impl ClassType for ImageDelegate {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "LinjeImageSessionDelegate";
    }

    impl DeclaredClass for ImageDelegate {
        type Ivars = RequestState;
    }

    unsafe impl NSObjectProtocol for ImageDelegate {}
    unsafe impl NSURLSessionDelegate for ImageDelegate {}

    unsafe impl NSURLSessionTaskDelegate for ImageDelegate {
        #[method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:)]
        fn URLSession_task_willPerformHTTPRedirection_newRequest_completionHandler(
            &self,
            _: &NSURLSession,
            _: &NSURLSessionTask,
            _: &NSHTTPURLResponse,
            _: &NSURLRequest,
            completion_handler: &block2::Block<dyn Fn(*mut NSURLRequest)>,
        ) {
            // Consent is for the original address. Returning nil declines the redirect.
            completion_handler.call((std::ptr::null_mut(),));
        }

        #[method(URLSession:task:didCompleteWithError:)]
        fn URLSession_task_didCompleteWithError(
            &self,
            _: &NSURLSession,
            _: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            let state = self.ivars();
            let bytes = state.bytes.lock().unwrap().take();
            let image = bytes.filter(|_| error.is_none()).and_then(|bytes| {
                ImageReader::new(Cursor::new(bytes))
                    .with_guessed_format()
                    .ok()
                    .and_then(assets::read_image)
            });
            if state.result.send(image).is_ok() {
                state.ctx.request_repaint();
            }
        }
    }

    unsafe impl NSURLSessionDataDelegate for ImageDelegate {
        #[method(URLSession:dataTask:didReceiveResponse:completionHandler:)]
        fn URLSession_dataTask_didReceiveResponse_completionHandler(
            &self,
            _: &NSURLSession,
            _: &NSURLSessionDataTask,
            response: &NSURLResponse,
            completion_handler: &block2::Block<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            let valid = response.isKindOfClass(NSHTTPURLResponse::class()) && unsafe {
                // The class check guarantees the HTTP response's statusCode method is available.
                let status: isize = objc2_blocks::msg_send![response, statusCode];
                (200..300).contains(&status) && response.expectedContentLength() <= MAX_DOWNLOAD as i64
            };
            let disposition = if valid {
                NSURLSessionResponseDisposition::NSURLSessionResponseAllow
            } else {
                self.ivars().bytes.lock().unwrap().take();
                NSURLSessionResponseDisposition::NSURLSessionResponseCancel
            };
            completion_handler.call((disposition,));
        }

        #[method(URLSession:dataTask:didReceiveData:)]
        fn URLSession_dataTask_didReceiveData(
            &self,
            _: &NSURLSession,
            task: &NSURLSessionDataTask,
            data: &NSData,
        ) {
            let mut buffer = self.ivars().bytes.lock().unwrap();
            let Some(bytes) = buffer.as_mut() else { return };
            if data.len() <= MAX_DOWNLOAD - bytes.len() {
                bytes.extend_from_slice(data.bytes());
            } else {
                *buffer = None;
                drop(buffer);
                unsafe { task.cancel() };
            }
        }
    }
);

pub(super) fn valid_address(address: &str) -> bool {
    unsafe { NSURL::URLWithString(&NSString::from_str(address)) }
        .is_some_and(|url| allowed_url(&url))
}

fn allowed_url(url: &NSURL) -> bool {
    unsafe {
        url.scheme()
            .is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("https"))
            && url.host().is_some_and(|host| !host.to_string().is_empty())
            && url.user().is_none()
            && url.password().is_none()
    }
}

pub(super) struct Fetch {
    pub(super) address: String,
    session: Retained<NSURLSession>,
    pub(super) result: mpsc::Receiver<Option<DynamicImage>>,
    pub(super) deadline: Instant,
}

impl Drop for Fetch {
    fn drop(&mut self) {
        unsafe { self.session.invalidateAndCancel() };
    }
}

impl Fetch {
    pub(super) fn start(address: String, ctx: &egui::Context) -> Option<Self> {
        let url = unsafe { NSURL::URLWithString(&NSString::from_str(&address)) }?;
        if !allowed_url(&url) {
            return None;
        }
        let (send, result) = mpsc::sync_channel(1);
        let delegate = ImageDelegate::alloc().set_ivars(RequestState {
            bytes: Mutex::new(Some(Vec::new())),
            result: send,
            ctx: ctx.clone(),
        });
        let delegate: Retained<ImageDelegate> = unsafe { msg_send_id![super(delegate), init] };
        // The ephemeral session is private to this request. Its serial delegate queue runs off the UI thread.
        let session = unsafe {
            let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
            configuration.setHTTPShouldSetCookies(false);
            configuration.setURLCredentialStorage(None);
            configuration.setURLCache(None);
            configuration.setTimeoutIntervalForResource(25.0);
            let session = NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &configuration,
                Some(ProtocolObject::from_ref(&*delegate)),
                None,
            );
            let mut request = NSMutableURLRequest::initWithURL_cachePolicy_timeoutInterval(
                NSMutableURLRequest::alloc(),
                &url,
                NSURLRequestCachePolicy::NSURLRequestReloadIgnoringLocalCacheData,
                12.0,
            );
            request.setHTTPShouldHandleCookies(false);
            session.dataTaskWithRequest(&request).resume();
            session
        };
        Some(Self {
            address,
            session,
            result,
            deadline: Instant::now() + Duration::from_secs(25),
        })
    }
}

#[test]
fn only_credential_free_https_is_allowed() {
    crate::platform::pool(|| {
        let allowed = |s: &str| {
            unsafe { NSURL::URLWithString(&NSString::from_str(s)) }
                .is_some_and(|url| allowed_url(&url))
        };
        for bad in [
            "http://example.org/photo.png",
            "file:///tmp/photo.png",
            "https://user:password@example.org/photo.png",
        ] {
            assert!(!allowed(bad));
        }
        assert!(allowed("https://example.org/photo.png"));
    });
}
