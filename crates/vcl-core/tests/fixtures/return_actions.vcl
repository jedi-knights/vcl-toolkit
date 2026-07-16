vcl 4.1;

backend default {
    .host = "127.0.0.1";
    .port = "8080";
}

sub vcl_recv {
    if (req.method == "PURGE") {
        return (purge);
    }
    return (hash);
}

sub vcl_hash {
    return (deliver); // EXPECT: VL200 — vcl_hash only allows fail/lookup
}

sub vcl_pass {
    return (fetch);
}

sub vcl_deliver {
    return (pipe); // EXPECT: VL200 — pipe belongs to vcl_recv/vcl_pipe, not vcl_deliver
}

sub my_helper {
    return (whatever_i_want); // no restriction on user subs
}
