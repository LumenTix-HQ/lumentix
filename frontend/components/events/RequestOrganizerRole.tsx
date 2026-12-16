"use client";

import { useState } from "react";
import { apiPost } from "@/lib/api-client";

export default function RequestOrganizerRole() {
    const [message, setMessage] = useState<string | null>(null);

    const request = async () => {
        try {
            await apiPost("users/me/request-role", { requestedRole: "ORGANIZER" });
            setMessage("Request sent. An admin will review it.");
        } catch (error) {
            setMessage(error instanceof Error ? error.message : "Could not send the request");
        }
    };

    return (
        <main className="min-h-screen px-4 pt-28 text-center text-white">
            <h1 className="mb-3 text-2xl font-bold">Organizer role required</h1>
            <p className="mb-6 text-sm text-gray-300">Only organizers can create events.</p>
            <button type="button" onClick={request} className="rounded-xl bg-purple-600 px-4 py-2 text-sm font-semibold">
                Request organizer role
            </button>
            {message && <p role="status" className="mt-4 text-sm text-gray-300">{message}</p>}
        </main>
    );
}
