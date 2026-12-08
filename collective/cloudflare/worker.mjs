// Autoference private staging boundary. No participant ingestion or execution.
// This module is deliberately safe even if a route is accidentally attached.
export default {
  async fetch() {
    return new Response(JSON.stringify({
      status: "disabled",
      research_collection: false
    }), {
      status: 503,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "no-store",
        "X-Content-Type-Options": "nosniff"
      }
    });
  }
};
