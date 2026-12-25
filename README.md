# BedClock

A modern, elegant, and customizable bedside clock application designed to make timekeeping simple and enjoyable.

## ✨ Features

- 🕒 Modern bedside clock interface.
- 🎨 Clean and user-friendly design.
- 🌤️ Local weather information.
- 📍 Automatic approximate location detection using IP geolocation.
- 🌍 Weather information based on the detected location.
- ⚡ Lightweight Rust application.
- 🔒 No hardcoded API keys or credentials.
- 📱 Designed with usability and simplicity in mind.

## 🌦️ Weather & Location

BedClock can automatically estimate the user's approximate location using their public IP address.

Location and weather services:
- **IPWho.is** – IP-based approximate location detection.
- **Open-Meteo** – Weather forecasts and weather information.

Location detection is not GPS-based and may be inaccurate, particularly when using a VPN or mobile network.

## 🛠️ Built With

- Rust
- Cargo
- External weather and geolocation APIs

## 📦 Installation

1. Visit the [Releases](../../releases) page.
2. Download the appropriate release for your platform.
3. Extract the downloaded archive if necessary.
4. Launch BedClock.

## 🔨 Building From Source

Make sure you have Rust and Cargo installed.

Clone the repository:

```bash
git clone YOUR_REPOSITORY_URL
cd bedclock
```

Build the project:

```bash
cargo build --release
```

Run the application:

```bash
cargo run --release
```

## 🔐 Privacy & Security

- Location is estimated through the user's public IP address.
- Weather information is retrieved from Open-Meteo.
- Internet access is required for online weather and location features.
- Avoid sharing personal information or sensitive data through public issues.

See the privacy practices of the external services:
- https://ipwho.is/
- https://open-meteo.com/

## 🗺️ Roadmap

- [ ] More clock customization options.
- [ ] Additional clock themes.
- [ ] Improved weather presentation.
- [ ] More personalization settings.
- [ ] Performance improvements.
- [ ] Additional platform support.

## 🤝 Contributing

Contributions, suggestions, and bug reports are welcome!

Feel free to open an issue or submit a pull request.

## 📄 License

A license has not yet been selected. Licensing information will be added once a license is chosen.

## ⭐ Support

If you like BedClock, consider giving the repository a star on GitHub!

---

**BedClock — Time, beautifully presented.**
Made with ❤️ by EZQ-ER.

## 👥 Contributors

- [EZQ-ER](https://github.com/EZQ-ER) — Creator and Lead Developer of BedClock.
