use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::header::{AUTHORIZATION, HeaderMap};
use laravel::axum::http::request::Parts;

use super::token::{self, Grant};
use crate::content::content_type::ContentType;
use crate::content::draft::DraftOf;
use crate::content::owner::Owner;
use crate::content::readable::{Audience, Readable};
use crate::content::refusal::Refusal;
use crate::content::{declared_entry_type, declared_global, declared_type};

const SCHEME: &[u8] = b"bearer";
const MOST_DEPTH_FOR_NOBODY: u64 = 1;
const MOST_DEPTH_FOR_A_TOKEN: u64 = 3;
const NEEDS_A_TOKEN: &str = "this needs an API token";

/// Who sent the request. Every API handler takes one, so a token that is not stored is refused on
/// every route, and entries can only be read, created, updated or trashed through what it hands out.
pub enum Caller {
    Nobody,
    Token(Grant),
}

/// A caller who may create, with the account the entry is made for.
pub struct Creator<'a> {
    pub readable: Readable<'a>,
    pub account_id: i64,
}

impl Caller {
    /// A type by its handle. Nobody is refused a handle that names no public type with the `401` of
    /// every type it may not read, so a private type answers as none does and guessing finds no
    /// handle; a public one of another shape than the route's is the `404` of a handle no type has.
    /// A token is listed every handle, so it is told which are not there.
    pub fn declared_type(&self, handle: &str) -> laravel::Result<&'static ContentType> {
        self.listed(handle)?;

        Ok(declared_type(handle)?)
    }

    /// As [`Caller::declared_type`], for a route of entry types.
    pub fn declared_entry_type(&self, handle: &str) -> laravel::Result<&'static ContentType> {
        self.listed(handle)?;

        Ok(declared_entry_type(handle)?)
    }

    /// As [`Caller::declared_type`], for a route of globals.
    pub fn declared_global(&self, handle: &str) -> laravel::Result<&'static ContentType> {
        self.listed(handle)?;

        Ok(declared_global(handle)?)
    }

    /// What a request that names a type is refused with, as this caller is told it: nobody is not told
    /// whether a handle is a type, so the `401` takes the place of any refusal that would say so.
    pub fn refusal_naming_a_type(&self, refusal: Refusal) -> laravel::Error {
        match self {
            Self::Nobody => Refusal::unlisted(),
            Self::Token(_) => refusal.into(),
        }
    }

    /// The type as this caller reads it: a `401` for nobody on a private type.
    pub fn read<'a>(&self, content_type: &'a ContentType) -> laravel::Result<Readable<'a>> {
        self.readable(content_type)
            .ok_or_else(|| Refusal::unauthenticated(NEEDS_A_TOKEN))
    }

    /// The type as its creator reads it, internal fields and all, since creating takes the `edit`
    /// that shows them: a `401` for nobody, public type or not, and a `403` for a token that may
    /// not.
    pub fn create<'a>(&self, content_type: &'a ContentType) -> laravel::Result<Creator<'a>> {
        let grant = self.signed_in()?;

        if !grant.may_create(content_type) {
            return Err(Refusal::forbidden("this token may not create entries of this type").into());
        }

        Ok(Creator {
            readable: Readable::new(content_type, true),
            account_id: grant.account_id,
        })
    }

    /// The type as the one who updates reads it, as for a create: a `401` for nobody and a `403` for
    /// a token that may not update an entry of this owner.
    pub fn update<'a>(&self, content_type: &'a ContentType, owner: Owner) -> laravel::Result<Readable<'a>> {
        if !self.signed_in()?.may_update(content_type, owner) {
            return Err(Refusal::forbidden("this token may not update this entry").into());
        }

        Ok(Readable::new(content_type, true))
    }

    /// The type as the one who saves, reads or discards this draft of it reads it, internal fields
    /// and all, since that takes `edit`: a `401` for nobody and a `403` for a token that may not.
    pub fn save_draft<'a>(&self, content_type: &'a ContentType, of: DraftOf) -> laravel::Result<Creator<'a>> {
        let grant = self.signed_in()?;

        if !grant.may_save_draft(content_type, of) {
            return Err(Refusal::forbidden("this token may not edit this draft").into());
        }

        Ok(Creator {
            readable: Readable::new(content_type, true),
            account_id: grant.account_id,
        })
    }

    /// The type as the one who publishes this draft reads it, which shows internal fields only to
    /// one who may edit too: a `401` for nobody and a `403` for a token that may not publish.
    pub fn publish_draft<'a>(&self, content_type: &'a ContentType, of: DraftOf) -> laravel::Result<Readable<'a>> {
        let grant = self.signed_in()?;

        if !grant.may_publish_draft(content_type, of) {
            return Err(Refusal::forbidden("this token may not publish this draft").into());
        }

        Ok(Readable::new(content_type, grant.may_edit(content_type)))
    }

    /// The global as its writer reads it, internal fields and all, since writing takes the `edit`
    /// that shows them: a `401` for nobody, public or not, and a `403` for a token that may not.
    pub fn write_global<'a>(&self, global: &'a ContentType) -> laravel::Result<Readable<'a>> {
        if !self.signed_in()?.may_write_global(global) {
            return Err(Refusal::forbidden("this token may not write this global").into());
        }

        Ok(Readable::new(global, true))
    }

    /// A `401` for nobody and a `403` for a token that may not trash an entry of this owner.
    pub fn delete(&self, content_type: &ContentType, owner: Owner) -> laravel::Result<()> {
        if !self.signed_in()?.may_delete(content_type, owner) {
            return Err(Refusal::forbidden("this token may not delete this entry").into());
        }

        Ok(())
    }

    /// Whether it sent a stored token, without which a restricted image or file is its id alone.
    pub fn holds_token(&self) -> bool {
        matches!(self, Self::Token(_))
    }

    /// The most levels of relations this caller may ask a read to follow.
    pub fn most_depth(&self) -> u64 {
        match self {
            Self::Nobody => MOST_DEPTH_FOR_NOBODY,
            Self::Token(_) => MOST_DEPTH_FOR_A_TOKEN,
        }
    }

    /// Whether a handle is one this caller is listed; every handle is, to a token.
    fn listed(&self, handle: &str) -> laravel::Result<()> {
        let is_listed = match self {
            Self::Nobody => crate::content::types()
                .iter()
                .any(|content_type| content_type.is_public && content_type.handle == handle),
            Self::Token(_) => true,
        };

        if is_listed {
            return Ok(());
        }

        Err(Refusal::unlisted())
    }

    fn signed_in(&self) -> laravel::Result<&Grant> {
        match self {
            Self::Nobody => Err(Refusal::unauthenticated(NEEDS_A_TOKEN)),
            Self::Token(grant) => Ok(grant),
        }
    }

    /// As [`Caller::read`], `None` for a type the caller is not to be listed.
    pub fn readable<'a>(&self, content_type: &'a ContentType) -> Option<Readable<'a>> {
        match self {
            Self::Nobody => content_type.is_public.then(|| Readable::for_nobody(content_type)),
            Self::Token(grant) => Some(Readable::new(content_type, grant.may_edit(content_type))),
        }
    }

    /// Every declared type the caller may read, in declaration order.
    pub fn readables(&self) -> impl Iterator<Item = Readable<'static>> {
        crate::content::types()
            .iter()
            .filter_map(|content_type| self.readable(content_type))
    }

    pub fn audience(&self) -> Audience {
        match self {
            Self::Nobody => Audience::Nobody,
            Self::Token(_) => Audience::Token,
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> laravel::Result<Self> {
        let Some(secret) = bearer_secret(&parts.headers) else {
            return Ok(Self::Nobody);
        };

        token::find(secret)
            .await?
            .map(Self::Token)
            .ok_or_else(|| Refusal::unauthenticated("this API token is not valid"))
    }
}

/// What follows `Bearer ` in the `Authorization` header, byte for byte. It is read as bytes so that
/// a secret that is not text is a bad token, not no token. Any other scheme is another layer's.
/// The scheme alone, which is what a server leaves of `Bearer ` once it trims the header's end,
/// names an empty secret: a bad token, never nobody.
fn bearer_secret(headers: &HeaderMap) -> Option<&[u8]> {
    let value = headers.get(AUTHORIZATION)?.as_bytes();
    let Some(space) = value.iter().position(|&byte| byte == b' ') else {
        return value.eq_ignore_ascii_case(SCHEME).then_some(&value[value.len()..]);
    };

    value[..space].eq_ignore_ascii_case(SCHEME).then(|| &value[space + 1..])
}

#[cfg(test)]
mod tests {
    use laravel::axum::http::header::HeaderValue;

    use super::*;

    fn secret_of(authorization: &[u8]) -> Option<Vec<u8>> {
        let value = HeaderValue::from_bytes(authorization).expect("a header value");
        let headers = HeaderMap::from_iter([(AUTHORIZATION, value)]);

        bearer_secret(&headers).map(<[u8]>::to_vec)
    }

    #[test]
    fn the_bearer_scheme_is_read_in_any_case_and_the_rest_kept_whole() {
        assert_eq!(secret_of(b"BeArEr mst_a"), Some(b"mst_a".to_vec()));
        assert_eq!(secret_of(b"Bearer  mst_a x"), Some(b" mst_a x".to_vec()));
        assert_eq!(secret_of(b"Bearer mst_\xff"), Some(b"mst_\xff".to_vec()));
    }

    #[test]
    fn the_scheme_alone_is_an_empty_secret() {
        assert_eq!(secret_of(b"Bearer"), Some(Vec::new()));
        assert_eq!(secret_of(b"bEARER"), Some(Vec::new()));
    }

    #[test]
    fn anything_else_carries_no_token() {
        for value in ["Basic mst_a", "mst_a", "Bearer\tmst_a", "xBearer mst_a"] {
            assert_eq!(secret_of(value.as_bytes()), None, "{value}");
        }
    }
}
