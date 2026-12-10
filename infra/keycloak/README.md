# BookFlow M2.1c Keycloak smoke environment

This isolated Compose project uses Keycloak 26.8.2 pinned to the verified amd64 digest
`sha256:410dba713cf9941eb26caf66ab3e382d7a5600b478906f476345503432cfaa51`.

The local-only admin and patient credentials are test fixtures, not runtime application credentials.
Direct Access Grants are disabled. The public client uses Authorization Code Flow with PKCE S256.
HTTP is enabled only in this isolated local environment; production Compose keeps HTTPS required.
