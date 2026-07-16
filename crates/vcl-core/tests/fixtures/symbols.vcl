vcl 4.1;

backend b1 {
    .host = "10.0.0.1";
    .port = "8080";
}

backend b2 { // EXPECT: VL102 — never referenced, and 2+ backends exist so it's not the implicit default
    .host = "10.0.0.2";
    .port = "8080";
}

backend dup {
    .host = "10.0.0.3";
    .port = "8080";
}

backend dup { // EXPECT: VL101 — duplicate backend name
    .host = "10.0.0.4";
    .port = "8080";
}

acl allowed {
    "127.0.0.1";
}

acl never_used { // EXPECT: VL102 — never referenced
    "10.0.0.0"/8;
}

sub helper {
    return;
}

sub vcl_recv {
    set req.backend_hint = b1;
    set req.backend_hint = dup;
    if (client.ip ~ allowed) {
        return (pass);
    }
    if (client.ip ~ not_an_acl) { // EXPECT: VL100 — not_an_acl is not declared
        return (pipe);
    }
    call helper;
    call missing_sub; // EXPECT: VL103 — missing_sub is not declared
    return (hash);
}
