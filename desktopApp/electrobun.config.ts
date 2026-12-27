import type { ElectrobunConfig } from "electrobun";

export default {
	app: {
		name: "mirror-receiver-enterprise",
		identifier: "stream.mirror.enterprise",
		// The Release workflow sets this from the tag.
		version: process.env.MIRROR_VERSION || "1.0.0",
	},
	build: {
		copy: {
			"dist/index.html": "views/mainview/index.html",
			"dist/assets": "views/mainview/assets",
			"bin": "bin",
		},
		watchIgnore: ["dist/**"],
		mac: {
			bundleCEF: false,
		},
		linux: {
			bundleCEF: false, // Fallback to system WebKit for stability on this machine
		},
		win: {
			bundleCEF: false,
		},
	},
} satisfies ElectrobunConfig;
