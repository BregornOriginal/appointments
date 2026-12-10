use std::{future::Future, pin::Pin};

use super::{ExternalIdentity, UserId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    Persistence,
    IncompatibleBackfill { issuer: String, subject: String },
}

pub trait IdentityRepository: Send + Sync {
    fn find_user_id<'a>(
        &'a self,
        identity: &'a ExternalIdentity,
    ) -> Pin<Box<dyn Future<Output = Result<Option<UserId>, IdentityError>> + Send + 'a>>;
}
