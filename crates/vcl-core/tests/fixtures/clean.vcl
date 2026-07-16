vcl 4.1;

import std;

backend default {
    .host = "127.0.0.1";
    .port = "8080";
}

acl trusted {
    "127.0.0.1";
    "10.0.0.0"/8;
}

sub vcl_recv {
    if (client.ip ~ trusted) {
        set req.http.X-Trusted = "yes";
    }
    if (req.method == "PURGE") {
        return (purge);
    }
    return (hash);
}

sub vcl_backend_response {
    set beresp.ttl = 60s;
    return (deliver);
}

sub vcl_deliver {
    unset resp.http.X-Trusted;
    return (deliver);
}
