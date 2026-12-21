//! Settings › General › Cloud transcription: the provider row, its model and
//! key rows, and their states.
//!
//! Not yet reviewed by native speakers, like their neighbouring tables.

/// Columns: Polish, Chinese (Simplified), Japanese, German, Spanish, Ukrainian.
#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Cloud transcription", ["Transkrypcja w chmurze", "云端转写", "クラウド文字起こし", "Cloud-Transkription", "Transcripción en la nube", "Хмарна транскрипція"]),
    ("Transcription provider", ["Dostawca transkrypcji", "转写服务商", "文字起こしプロバイダー", "Transkriptionsanbieter", "Proveedor de transcripción", "Постачальник транскрипції"]),
    ("On this device", ["Na tym urządzeniu", "在此设备上", "このデバイス上", "Auf diesem Gerät", "En este dispositivo", "На цьому пристрої"]),
    ("Audio stays on this computer", ["Dźwięk zostaje na tym komputerze", "音频保留在这台电脑上", "音声はこのコンピューター内に留まります", "Der Ton bleibt auf diesem Computer", "El audio se queda en este ordenador", "Звук залишається на цьому комп'ютері"]),
    ("Add an API key to use {provider}. Audio is sent there instead of using the local speech model.", ["Dodaj klucz API, aby użyć {provider}. Dźwięk jest tam wysyłany zamiast używać lokalnego modelu mowy.", "添加 API 密钥以使用 {provider}。音频会发送到那里，而不是使用本地语音模型。", "{provider} を使うには API キーを追加してください。音声はローカルの音声モデルの代わりにそこへ送信されます。", "Füge einen API-Schlüssel hinzu, um {provider} zu nutzen. Der Ton wird dorthin gesendet, statt das lokale Sprachmodell zu verwenden.", "Añade una clave API para usar {provider}. El audio se envía allí en lugar de usar el modelo de voz local.", "Додайте API-ключ, щоб використовувати {provider}. Звук надсилається туди замість використання локальної мовної моделі."]),
    ("Add a base URL and model to use {provider}. Audio is sent there instead of using the local speech model.", ["Dodaj adres bazowy i model, aby użyć {provider}. Dźwięk jest tam wysyłany zamiast używać lokalnego modelu mowy.", "添加基础 URL 和模型以使用 {provider}。音频会发送到那里，而不是使用本地语音模型。", "{provider} を使うにはベース URL とモデルを追加してください。音声はローカルの音声モデルの代わりにそこへ送信されます。", "Füge eine Basis-URL und ein Modell hinzu, um {provider} zu nutzen. Der Ton wird dorthin gesendet, statt das lokale Sprachmodell zu verwenden.", "Añade una URL base y un modelo para usar {provider}. El audio se envía allí en lugar de usar el modelo de voz local.", "Додайте базову URL-адресу й модель, щоб використовувати {provider}. Звук надсилається туди замість використання локальної мовної моделі."]),
    ("Uses your API key; audio is sent to {provider} instead of using the local speech model.", ["Używa twojego klucza API; dźwięk jest wysyłany do {provider} zamiast używać lokalnego modelu mowy.", "使用你的 API 密钥；音频会发送到 {provider}，而不是使用本地语音模型。", "API キーを使用します。音声はローカルの音声モデルの代わりに {provider} へ送信されます。", "Verwendet deinen API-Schlüssel; der Ton wird an {provider} gesendet, statt das lokale Sprachmodell zu verwenden.", "Usa tu clave API; el audio se envía a {provider} en lugar de usar el modelo de voz local.", "Використовує ваш API-ключ; звук надсилається до {provider} замість використання локальної мовної моделі."]),
    ("Audio is sent to {} instead of using the local speech model.", ["Dźwięk jest wysyłany do {}, zamiast używać lokalnego modelu mowy.", "音频会发送到 {}，而不是使用本地语音模型。", "音声はローカルの音声モデルの代わりに {} へ送信されます。", "Der Ton wird an {} gesendet, statt das lokale Sprachmodell zu verwenden.", "El audio se envía a {} en lugar de usar el modelo de voz local.", "Звук надсилається до {}, замість використання локальної мовної моделі."]),
    ("API key", ["Klucz API", "API 密钥", "API キー", "API-Schlüssel", "Clave API", "API-ключ"]),
    ("Base URL", ["Adres bazowy URL", "基础 URL", "ベース URL", "Basis-URL", "URL base", "Базова URL-адреса"]),
    ("Not set", ["Nie ustawiono", "未设置", "未設定", "Nicht festgelegt", "Sin configurar", "Не задано"]),
    ("From your environment", ["Z twojego środowiska", "来自你的环境", "環境変数から", "Aus deiner Umgebung", "De tu entorno", "З вашого середовища"]),
    ("Paste your API key", ["Wklej swój klucz API", "粘贴你的 API 密钥", "API キーを貼り付け", "API-Schlüssel einfügen", "Pega tu clave API", "Вставте свій API-ключ"]),
    ("e.g. whisper-1", ["np. whisper-1", "例如 whisper-1", "例: whisper-1", "z. B. whisper-1", "p. ej., whisper-1", "напр. whisper-1"]),
    ("e.g. https://api.example.com/v1", ["np. https://api.example.com/v1", "例如 https://api.example.com/v1", "例: https://api.example.com/v1", "z. B. https://api.example.com/v1", "p. ej., https://api.example.com/v1", "напр. https://api.example.com/v1"]),
    ("The model id the endpoint expects", ["Identyfikator modelu, którego oczekuje punkt końcowy", "端点期望的模型 ID", "エンドポイントが期待するモデル ID", "Die Modell-ID, die der Endpunkt erwartet", "El id de modelo que espera el endpoint", "Ідентифікатор моделі, який очікує кінцева точка"]),
    ("Up to /v1; Hex appends /audio/transcriptions", ["Do /v1; Hex dopisuje /audio/transcriptions", "到 /v1 为止；Hex 会追加 /audio/transcriptions", "/v1 まで。Hex が /audio/transcriptions を付け加えます", "Bis /v1; Hex hängt /audio/transcriptions an", "Hasta /v1; Hex añade /audio/transcriptions", "До /v1; Hex додає /audio/transcriptions"]),
];

#[rustfmt::skip]
pub(super) const FRENCH: &[(&str, &str)] = &[
    ("Cloud transcription", "Transcription dans le cloud"),
    ("Transcription provider", "Fournisseur de transcription"),
    ("On this device", "Sur cet appareil"),
    ("Audio stays on this computer", "Le son reste sur cet ordinateur"),
    ("Add an API key to use {provider}. Audio is sent there instead of using the local speech model.", "Ajoutez une clé API pour utiliser {provider}. Le son y est envoyé au lieu d'utiliser le modèle vocal local."),
    ("Add a base URL and model to use {provider}. Audio is sent there instead of using the local speech model.", "Ajoutez une URL de base et un modèle pour utiliser {provider}. Le son y est envoyé au lieu d'utiliser le modèle vocal local."),
    ("Uses your API key; audio is sent to {provider} instead of using the local speech model.", "Utilise votre clé API ; le son est envoyé à {provider} au lieu d'utiliser le modèle vocal local."),
    ("Audio is sent to {} instead of using the local speech model.", "Le son est envoyé à {} au lieu d'utiliser le modèle vocal local."),
    ("API key", "Clé API"),
    ("Base URL", "URL de base"),
    ("Not set", "Non définie"),
    ("From your environment", "Depuis votre environnement"),
    ("Paste your API key", "Collez votre clé API"),
    ("e.g. whisper-1", "ex. whisper-1"),
    ("e.g. https://api.example.com/v1", "ex. https://api.example.com/v1"),
    ("The model id the endpoint expects", "L'identifiant de modèle attendu par le point de terminaison"),
    ("Up to /v1; Hex appends /audio/transcriptions", "Jusqu'à /v1 ; Hex ajoute /audio/transcriptions"),
];

#[rustfmt::skip]
pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    ("Cloud transcription", "Transcrição na nuvem"),
    ("Transcription provider", "Provedor de transcrição"),
    ("On this device", "Neste dispositivo"),
    ("Audio stays on this computer", "O áudio fica neste computador"),
    ("Add an API key to use {provider}. Audio is sent there instead of using the local speech model.", "Adicione uma chave de API para usar {provider}. O áudio é enviado para lá em vez de usar o modelo de fala local."),
    ("Add a base URL and model to use {provider}. Audio is sent there instead of using the local speech model.", "Adicione uma URL base e um modelo para usar {provider}. O áudio é enviado para lá em vez de usar o modelo de fala local."),
    ("Uses your API key; audio is sent to {provider} instead of using the local speech model.", "Usa sua chave de API; o áudio é enviado para {provider} em vez de usar o modelo de fala local."),
    ("Audio is sent to {} instead of using the local speech model.", "O áudio é enviado para {} em vez de usar o modelo de fala local."),
    ("API key", "Chave de API"),
    ("Base URL", "URL base"),
    ("Not set", "Não definida"),
    ("From your environment", "Do seu ambiente"),
    ("Paste your API key", "Cole sua chave de API"),
    ("e.g. whisper-1", "ex.: whisper-1"),
    ("e.g. https://api.example.com/v1", "ex.: https://api.example.com/v1"),
    ("The model id the endpoint expects", "O id de modelo que o endpoint espera"),
    ("Up to /v1; Hex appends /audio/transcriptions", "Até /v1; Hex acrescenta /audio/transcriptions"),
];

#[rustfmt::skip]
pub(super) const RUSSIAN: &[(&str, &str)] = &[
    ("Cloud transcription", "Облачная транскрипция"),
    ("Transcription provider", "Поставщик транскрипции"),
    ("On this device", "На этом устройстве"),
    ("Audio stays on this computer", "Звук остаётся на этом компьютере"),
    ("Add an API key to use {provider}. Audio is sent there instead of using the local speech model.", "Добавьте API-ключ, чтобы использовать {provider}. Звук отправляется туда вместо использования локальной речевой модели."),
    ("Add a base URL and model to use {provider}. Audio is sent there instead of using the local speech model.", "Добавьте базовый URL и модель, чтобы использовать {provider}. Звук отправляется туда вместо использования локальной речевой модели."),
    ("Uses your API key; audio is sent to {provider} instead of using the local speech model.", "Использует ваш API-ключ; звук отправляется в {provider} вместо использования локальной речевой модели."),
    ("Audio is sent to {} instead of using the local speech model.", "Звук отправляется в {} вместо использования локальной речевой модели."),
    ("API key", "API-ключ"),
    ("Base URL", "Базовый URL"),
    ("Not set", "Не задан"),
    ("From your environment", "Из вашего окружения"),
    ("Paste your API key", "Вставьте свой API-ключ"),
    ("e.g. whisper-1", "напр. whisper-1"),
    ("e.g. https://api.example.com/v1", "напр. https://api.example.com/v1"),
    ("The model id the endpoint expects", "Идентификатор модели, который ожидает конечная точка"),
    ("Up to /v1; Hex appends /audio/transcriptions", "До /v1; Hex добавляет /audio/transcriptions"),
];

#[rustfmt::skip]
pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    ("Cloud transcription", "Felhőalapú átírás"),
    ("Transcription provider", "Átírás-szolgáltató"),
    ("On this device", "Ezen az eszközön"),
    ("Audio stays on this computer", "A hang ezen a gépen marad"),
    ("Add an API key to use {provider}. Audio is sent there instead of using the local speech model.", "Adj hozzá egy API-kulcsot a {provider} használatához. A hang oda kerül elküldésre a helyi beszédmodell helyett."),
    ("Add a base URL and model to use {provider}. Audio is sent there instead of using the local speech model.", "Adj hozzá egy alap URL-t és egy modellt a {provider} használatához. A hang oda kerül elküldésre a helyi beszédmodell helyett."),
    ("Uses your API key; audio is sent to {provider} instead of using the local speech model.", "Az API-kulcsodat használja; a hang a helyi beszédmodell helyett a következőhöz kerül elküldésre: {provider}."),
    ("Audio is sent to {} instead of using the local speech model.", "A hang a helyi beszédmodell helyett ide kerül elküldésre: {}."),
    ("API key", "API-kulcs"),
    ("Base URL", "Alap URL"),
    ("Not set", "Nincs beállítva"),
    ("From your environment", "A környezetedből"),
    ("Paste your API key", "Illeszd be az API-kulcsodat"),
    ("e.g. whisper-1", "pl. whisper-1"),
    ("e.g. https://api.example.com/v1", "pl. https://api.example.com/v1"),
    ("The model id the endpoint expects", "A végpont által várt modellazonosító"),
    ("Up to /v1; Hex appends /audio/transcriptions", "/v1-ig; a Hex hozzáfűzi a /audio/transcriptions elemet"),
];

#[rustfmt::skip]
pub(super) const TURKISH: &[(&str, &str)] = &[
    ("Cloud transcription", "Bulut transkripsiyonu"),
    ("Transcription provider", "Transkripsiyon sağlayıcısı"),
    ("On this device", "Bu cihazda"),
    ("Audio stays on this computer", "Ses bu bilgisayarda kalır"),
    ("Add an API key to use {provider}. Audio is sent there instead of using the local speech model.", "{provider} kullanmak için bir API anahtarı ekleyin. Ses, yerel konuşma modeli yerine oraya gönderilir."),
    ("Add a base URL and model to use {provider}. Audio is sent there instead of using the local speech model.", "{provider} kullanmak için bir temel URL ve model ekleyin. Ses, yerel konuşma modeli yerine oraya gönderilir."),
    ("Uses your API key; audio is sent to {provider} instead of using the local speech model.", "API anahtarınızı kullanır; ses, yerel konuşma modeli yerine {provider} adresine gönderilir."),
    ("Audio is sent to {} instead of using the local speech model.", "Ses, yerel konuşma modeli yerine {} adresine gönderilir."),
    ("API key", "API anahtarı"),
    ("Base URL", "Temel URL"),
    ("Not set", "Ayarlanmadı"),
    ("From your environment", "Ortamınızdan"),
    ("Paste your API key", "API anahtarınızı yapıştırın"),
    ("e.g. whisper-1", "örn. whisper-1"),
    ("e.g. https://api.example.com/v1", "örn. https://api.example.com/v1"),
    ("The model id the endpoint expects", "Uç noktanın beklediği model kimliği"),
    ("Up to /v1; Hex appends /audio/transcriptions", "/v1'e kadar; Hex /audio/transcriptions ekler"),
];
