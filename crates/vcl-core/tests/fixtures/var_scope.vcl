vcl 4.1;

backend default {
    .host = "127.0.0.1";
    .port = "8080";
}

sub vcl_recv {
    if (beresp.status == 200) { // EXPECT: VL301 — beresp doesn't exist yet in vcl_recv
        set req.http.X-Seen = "yes";
    }
    set req.proto = "HTTP/1.1"; // EXPECT: VL300 — req.proto is read-only in VCL 4.1
    return (hash);
}

sub vcl_backend_response {
    if (beresp.status == 200) {
        set beresp.ttl = 5s;
    }
    return (deliver);
}

sub vcl_deliver {
    set resp.do_esi = true;
    return (deliver);
}
