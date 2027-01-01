// @name Cat Jam Synced
// @description Makes a cat jam on the album cover in sync with your music's tempo.
// @about Fetches the current track's tempo (BPM), picks the closest matching pre-rendered H.264 MP4 loop (70-180 BPM), and displays it on the album cover via Mystify.player.setCoverVideo().
// @icon Cat
// @category Appearance, Playback
// @example Toggle or customize: Enable Cat Jam in Settings -> Extensions, or set a custom {bpm} MP4 URL template and fallback tempo.
// @version 1.0.0
// @author omar-bakrr
// @permission network


(function CatDancing() {
    const { Player } = Spicetify;
    const { settings, player, catalog } = Mystify;

    const DEFAULT_URL = "https://github.com/omar-bakrr/mystify-catjam-assets/raw/refs/heads/main/catjam/catjam_{bpm}.mp4";

    settings.define([
        { id: "enabled", type: "toggle", label: "Enable Cat Dancing", default: true },
        {
            id: "url",
            type: "text",
            label: "Custom Cat Video URL (.mp4)",
            placeholder: "https://.../catjam_{bpm}.mp4",
            description: "H.264 MP4 only. {bpm} is replaced by 70, 75 ... 180.",
            default: DEFAULT_URL,
        },
        {
            id: "defaultBpm",
            type: "slider",
            label: "Default BPM (when track tempo is unavailable)",
            min: 70,
            max: 180,
            step: 5,
            default: 120,
        },
        {
            id: "adjust",
            type: "toggle",
            label: "Adjust BPM using danceability & energy",
            description: "Not available: Mystify gives extensions the track tempo only.",
            default: false,
            disabled: true,
        },
    ]);

    // An empty field saved by the earlier version would hide the new default.
    if (!settings.get("url")) settings.set("url", DEFAULT_URL);

    let generation = 0;
    let showing = false;

    function clear() {
        if (!showing) return;
        showing = false;
        player.setCoverVideo(null);
    }

    // Halve or double into 70..180 (stays on the beat), then round to the nearest file.
    function bucket(bpm) {
        while (bpm > 182.5) bpm /= 2;
        while (bpm < 67.5) bpm *= 2;
        return Math.min(180, Math.max(70, Math.round(bpm / 5) * 5));
    }

    async function refresh() {
        const current = ++generation;
        const uri = Player.data?.item?.uri;
        const url = String(settings.get("url") || "").trim() || DEFAULT_URL;
        if (!settings.get("enabled") || !uri) return clear();

        let bpm = Number(settings.get("defaultBpm")) || 120;
        if (url.includes("{bpm}")) {
            try {
                const tempos = await catalog.getTempos([uri]);
                if (tempos?.[uri]?.bpm > 0) bpm = tempos[uri].bpm;
            } catch (error) {
                console.warn("[CatJam] No tempo:", String(error));
            }
        }
        // A newer song or setting took over while waiting.
        if (current !== generation) return;

        showing = true;
        player.setCoverVideo(url.replaceAll("{bpm}", String(bucket(bpm))));
    }

    // Wait for typing and slider dragging to stop before downloading.
    let pending;
    settings.onChange(() => {
        clearTimeout(pending);
        pending = setTimeout(refresh, 600);
    });

    Player.addEventListener("songchange", refresh);
    refresh();
})();