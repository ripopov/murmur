use base64::{Engine, engine::general_purpose::STANDARD};
use gpui_mobile::android::jni as bridge;
use jni::objects::JValue;
use keyring::{
    Error, Result,
    credential::{Credential, CredentialApi, CredentialBuilderApi},
};
use std::any::Any;

pub struct Builder;
struct Entry(String);
impl CredentialBuilderApi for Builder {
    fn build(&self, _: Option<&str>, service: &str, user: &str) -> Result<Box<Credential>> {
        Ok(Box::new(Entry(format!("{service}/{user}"))))
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
fn unavailable() -> Error {
    Error::PlatformFailure("Android Keystore unavailable".into())
}
impl Entry {
    fn access(&self, op: &str, data: &[u8]) -> Result<Vec<u8>> {
        let reply=bridge::with_env(|env| {
            let activity=bridge::activity(env)?;
            let class=bridge::find_app_class(env,"dev.gpui.mobile.MurmurVault")?;
            let name=env.new_string(&self.0).map_err(|e|e.to_string())?;
            let operation=env.new_string(op).map_err(|e|e.to_string())?;
            let value=env.new_string(STANDARD.encode(data)).map_err(|e|e.to_string())?;
            let response=env.call_static_method(&class,jni::jni_str!("access"),jni::jni_sig!("(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
               &[JValue::Object(&activity),JValue::Object(&name),JValue::Object(&operation),JValue::Object(&value)])
                .and_then(|v|v.l()).map_err(|e|e.to_string())?;
            Ok(bridge::get_string(env,&response))
        }).map_err(|_|unavailable())?;
        if reply == "missing" {
            return Err(Error::NoEntry);
        }
        STANDARD
            .decode(reply.strip_prefix("ok").ok_or_else(unavailable)?)
            .map_err(|_| unavailable())
    }
}
impl CredentialApi for Entry {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn set_secret(&self, data: &[u8]) -> Result<()> {
        self.access("write", data).map(drop)
    }
    fn get_secret(&self) -> Result<Vec<u8>> {
        self.access("read", &[])
    }
    fn delete_credential(&self) -> Result<()> {
        self.access("delete", &[]).map(drop)
    }
}
