// Jeu d'emojis Unicode embarqué (aucun téléchargement). Noms courts façon Discord (:heart:).
// Format compact : « emoji nom[,alias] » séparés par « | ».

import { core } from "../state/core.svelte";
import { EMOJI_FR } from "./emojiFr";

export interface UnicodeEmoji {
  char: string;
  name: string;
  aliases: string[];
  category: EmojiCategoryId;
}

export type EmojiCategoryId = "people" | "nature" | "food" | "activity" | "travel" | "objects" | "symbols" | "flags";

export const EMOJI_CATEGORIES: { id: EmojiCategoryId; label: string }[] = [
  { id: "people", label: "Personnes" },
  { id: "nature", label: "Nature" },
  { id: "food", label: "Nourriture" },
  { id: "activity", label: "Activités" },
  { id: "travel", label: "Voyages" },
  { id: "objects", label: "Objets" },
  { id: "symbols", label: "Symboles" },
  { id: "flags", label: "Drapeaux" },
];

const RAW: Record<EmojiCategoryId, string> = {
  people:
    "😀 grinning|😃 smiley|😄 smile|😁 grin|😆 laughing,satisfied|😅 sweat_smile|🤣 rofl,rolling_on_the_floor_laughing|😂 joy|🙂 slight_smile|🙃 upside_down|😉 wink|😊 blush|😇 innocent|🥰 smiling_face_with_3_hearts|😍 heart_eyes|🤩 star_struck|😘 kissing_heart|😗 kissing|😋 yum|😛 stuck_out_tongue|😜 stuck_out_tongue_winking_eye|🤪 zany_face|😝 stuck_out_tongue_closed_eyes|🤑 money_mouth|🤗 hugging|🤭 hand_over_mouth|🤫 shushing_face|🤔 thinking|🤐 zipper_mouth|🤨 face_with_raised_eyebrow|😐 neutral_face|😑 expressionless|😶 no_mouth|😏 smirk|😒 unamused|🙄 rolling_eyes|😬 grimacing|😌 relieved|😔 pensive|😪 sleepy|🤤 drooling_face|😴 sleeping|😷 mask|🤒 thermometer_face|🤕 head_bandage|🤢 nauseated_face|🤮 face_vomiting|🥵 hot_face|🥶 cold_face|🥴 woozy_face|😵 dizzy_face|🤯 exploding_head|🤠 cowboy|🥳 partying_face|😎 sunglasses|🤓 nerd|🧐 face_with_monocle|😕 confused|😟 worried|🙁 slight_frown|😮 open_mouth|😯 hushed|😲 astonished|😳 flushed|🥺 pleading_face|😦 frowning|😧 anguished|😨 fearful|😰 cold_sweat|😥 disappointed_relieved|😢 cry|😭 sob|😱 scream|😖 confounded|😣 persevere|😞 disappointed|😓 sweat|😩 weary|😫 tired_face|🥱 yawning_face|😤 triumph|😡 rage|😠 angry|🤬 face_with_symbols_over_mouth|😈 smiling_imp|💀 skull|💩 poop|🤡 clown|👻 ghost|👽 alien|🤖 robot|😺 smiley_cat|😸 smile_cat|😹 joy_cat|😻 heart_eyes_cat|👋 wave|🤚 raised_back_of_hand|✋ raised_hand|🖖 vulcan|👌 ok_hand|🤏 pinching_hand|✌️ v|🤞 fingers_crossed|🤟 love_you_gesture|🤘 metal|🤙 call_me|👈 point_left|👉 point_right|👆 point_up_2|👇 point_down|☝️ point_up|👍 thumbsup,+1|👎 thumbsdown,-1|✊ fist|👊 punch|🤛 left_facing_fist|🤜 right_facing_fist|👏 clap|🙌 raised_hands|👐 open_hands|🤲 palms_up_together|🤝 handshake|🙏 pray|✍️ writing_hand|💪 muscle|🧠 brain|👀 eyes|👁️ eye|👅 tongue|👄 lips|👶 baby|🧒 child|👦 boy|👧 girl|🧑 adult|👨 man|👩 woman|🧓 older_adult|🙅 no_good|🙆 ok_woman|💁 information_desk_person|🙋 raising_hand|🤦 face_palm|🤷 shrug|🧑‍💻 technologist|🧑‍🍳 cook|🧑‍🎨 artist|🧑‍🚀 astronaut|🥷 ninja|🦸 superhero|🧙 mage|🧛 vampire|🧜 merperson|🧚 fairy|💃 dancer|🕺 man_dancing|👯 dancers|🚶 walking|🏃 runner",
  nature:
    "🐶 dog|🐱 cat|🐭 mouse|🐹 hamster|🐰 rabbit|🦊 fox|🐻 bear|🐼 panda_face|🐨 koala|🐯 tiger|🦁 lion_face|🐮 cow|🐷 pig|🐸 frog|🐵 monkey_face|🙈 see_no_evil|🙉 hear_no_evil|🙊 speak_no_evil|🐔 chicken|🐧 penguin|🐦 bird|🐤 baby_chick|🦆 duck|🦅 eagle|🦉 owl|🦇 bat|🐺 wolf|🐗 boar|🐴 horse|🦄 unicorn|🐝 bee|🐛 bug|🦋 butterfly|🐌 snail|🐞 lady_beetle|🐢 turtle|🐍 snake|🦎 lizard|🐙 octopus|🦑 squid|🦀 crab|🐠 tropical_fish|🐟 fish|🐬 dolphin|🐳 whale|🦈 shark|🐊 crocodile|🦓 zebra|🦒 giraffe|🐘 elephant|🦔 hedgehog|🐾 feet,paw_prints|🌵 cactus|🎄 christmas_tree|🌲 evergreen_tree|🌳 deciduous_tree|🌴 palm_tree|🌱 seedling|🌿 herb|☘️ shamrock|🍀 four_leaf_clover|🍁 maple_leaf|🍂 fallen_leaf|🍄 mushroom|🌷 tulip|🌹 rose|🌺 hibiscus|🌸 cherry_blossom|🌼 blossom|🌻 sunflower|🌞 sun_with_face|🌝 full_moon_with_face|🌙 crescent_moon|⭐ star|🌟 star2|✨ sparkles|⚡ zap|🔥 fire|🌈 rainbow|☀️ sunny|⛅ partly_sunny|☁️ cloud|🌧️ cloud_rain|⛈️ thunder_cloud_rain|❄️ snowflake|☃️ snowman2|🌊 ocean|💧 droplet",
  food:
    "🍏 green_apple|🍎 apple|🍐 pear|🍊 tangerine|🍋 lemon|🍌 banana|🍉 watermelon|🍇 grapes|🍓 strawberry|🫐 blueberries|🍈 melon|🍒 cherries|🍑 peach|🥭 mango|🍍 pineapple|🥥 coconut|🥝 kiwi|🍅 tomato|🍆 eggplant|🥑 avocado|🥦 broccoli|🥕 carrot|🌽 corn|🌶️ hot_pepper|🥔 potato|🥐 croissant|🥖 french_bread|🧀 cheese|🥚 egg|🍳 cooking|🥞 pancakes|🥓 bacon|🍗 poultry_leg|🍖 meat_on_bone|🌭 hotdog|🍔 hamburger|🍟 fries|🍕 pizza|🥪 sandwich|🌮 taco|🌯 burrito|🥗 salad|🍝 spaghetti|🍜 ramen|🍲 stew|🍣 sushi|🍱 bento|🥟 dumpling|🍤 fried_shrimp|🍙 rice_ball|🍚 rice|🍰 cake|🎂 birthday|🧁 cupcake|🍮 custard|🍭 lollipop|🍬 candy|🍫 chocolate_bar|🍿 popcorn|🍩 doughnut|🍪 cookie|☕ coffee|🍵 tea|🧃 beverage_box|🥤 cup_with_straw|🍺 beer|🍻 beers|🥂 champagne_glass|🍷 wine_glass|🍸 cocktail|🍹 tropical_drink|🧉 mate|🧊 ice_cube",
  activity:
    "⚽ soccer|🏀 basketball|🏈 football|⚾ baseball|🎾 tennis|🏐 volleyball|🏉 rugby_football|🎱 8ball|🏓 ping_pong|🏸 badminton|🥅 goal|🏒 hockey|🏏 cricket_game|⛳ golf|🏹 bow_and_arrow|🎣 fishing_pole_and_fish|🥊 boxing_glove|🥋 martial_arts_uniform|⛸️ ice_skate|🎿 ski|🛷 sled|🏂 snowboarder|🏋️ lifter|🤸 person_doing_cartwheel|🧗 person_climbing|🚴 bicyclist|🏆 trophy|🥇 first_place|🥈 second_place|🥉 third_place|🏅 medal|🎖️ military_medal|🎗️ reminder_ribbon|🎫 ticket|🎪 circus_tent|🎭 performing_arts|🎨 art|🎬 clapper|🎤 microphone|🎧 headphones|🎼 musical_score|🎹 musical_keyboard|🥁 drum|🎷 saxophone|🎺 trumpet|🎸 guitar|🎻 violin|🎲 game_die|♟️ chess_pawn|🎯 dart|🎳 bowling|🎮 video_game|🕹️ joystick|🧩 jigsaw|🎰 slot_machine",
  travel:
    "🚗 red_car|🚕 taxi|🚙 blue_car|🚌 bus|🚎 trolleybus|🏎️ race_car|🚓 police_car|🚑 ambulance|🚒 fire_engine|🚐 minibus|🛻 pickup_truck|🚚 truck|🚜 tractor|🛵 motor_scooter|🏍️ motorcycle|🚲 bike|🛴 scooter|🚨 rotating_light|🚄 bullettrain_side|🚅 bullettrain_front|🚆 train2|🚇 metro|✈️ airplane|🛫 airplane_departure|🛬 airplane_arriving|🚀 rocket|🛸 flying_saucer|🚁 helicopter|⛵ sailboat|🚤 speedboat|🛳️ cruise_ship|⚓ anchor|🗺️ map|🗿 moyai|🗽 statue_of_liberty|🗼 tokyo_tower|🏰 european_castle|🏯 japanese_castle|🎡 ferris_wheel|🎢 roller_coaster|⛲ fountain|⛱️ beach_umbrella|🏖️ beach|🏝️ island|🏔️ mountain_snow|⛰️ mountain|🌋 volcano|🏕️ camping|🏠 house|🏡 house_with_garden|🏢 office|🏥 hospital|🏦 bank|🏨 hotel|🏪 convenience_store|🏫 school|⛪ church|🌃 night_with_stars|🌆 city_dusk|🌅 sunrise|🌄 sunrise_over_mountains|🌉 bridge_at_night",
  objects:
    "⌚ watch|📱 mobile_phone|💻 computer|⌨️ keyboard|🖥️ desktop|🖨️ printer|🖱️ mouse_three_button|💽 minidisc|💾 floppy_disk|💿 cd|📀 dvd|📷 camera|📸 camera_with_flash|📹 video_camera|🎥 movie_camera|📞 telephone_receiver|☎️ telephone|📺 tv|📻 radio|🎙️ microphone2|⏰ alarm_clock|⌛ hourglass|⏳ hourglass_flowing_sand|📡 satellite|🔋 battery|🔌 electric_plug|💡 bulb|🔦 flashlight|🕯️ candle|🧯 fire_extinguisher|💸 money_with_wings|💵 dollar|💶 euro|💰 moneybag|💳 credit_card|💎 gem|⚖️ scales|🔧 wrench|🔨 hammer|🛠️ tools|⛏️ pick|🔩 nut_and_bolt|⚙️ gear|🧱 bricks|🔫 gun|💣 bomb|🔪 knife|🛡️ shield|🔮 crystal_ball|💊 pill|💉 syringe|🧬 dna|🔬 microscope|🔭 telescope|🧹 broom|🧺 basket|🧻 roll_of_paper|🚽 toilet|🛁 bathtub|🔑 key|🗝️ key2|🚪 door|🛋️ couch|🛏️ bed|🧸 teddy_bear|🎁 gift|🎈 balloon|🎉 tada|🎊 confetti_ball|✉️ envelope|📦 package|📝 pencil|✏️ pencil2|📌 pushpin|📎 paperclip|✂️ scissors|📁 file_folder|📅 date|📊 bar_chart|📈 chart_with_upwards_trend|📚 books|📖 book|🔒 lock|🔓 unlock|🔐 closed_lock_with_key",
  symbols:
    "❤️ heart,red_heart|🧡 orange_heart|💛 yellow_heart|💚 green_heart|💙 blue_heart|💜 purple_heart|🖤 black_heart|🤍 white_heart|🤎 brown_heart|💔 broken_heart|❣️ heart_exclamation|💕 two_hearts|💞 revolving_hearts|💓 heartbeat|💗 heartpulse|💖 sparkling_heart|💘 cupid|💝 gift_heart|💯 100|✅ white_check_mark|☑️ ballot_box_with_check|✔️ heavy_check_mark|❌ x|❎ negative_squared_cross_mark|➕ heavy_plus_sign|➖ heavy_minus_sign|➗ heavy_division_sign|❓ question|❔ grey_question|❗ exclamation|❕ grey_exclamation|‼️ bangbang|⁉️ interrobang|⚠️ warning|🚫 no_entry_sign|⛔ no_entry|🔞 underage|📵 no_mobile_phones|♻️ recycle|💤 zzz|💢 anger|💬 speech_balloon|💭 thought_balloon|🗯️ anger_right|🔴 red_circle|🟠 orange_circle|🟡 yellow_circle|🟢 green_circle|🔵 blue_circle|🟣 purple_circle|⚫ black_circle|⚪ white_circle|🟥 red_square|🟦 blue_square|🟩 green_square|🔺 small_red_triangle|🔻 small_red_triangle_down|💠 diamond_shape_with_a_dot_inside|🔘 radio_button|🆗 ok|🆕 new|🆒 cool|🆓 free|🆘 sos|🔝 top|🔜 soon|♾️ infinity|🎵 musical_note|🎶 notes|➡️ arrow_right|⬅️ arrow_left|⬆️ arrow_up|⬇️ arrow_down|🔄 arrows_counterclockwise|🔁 repeat|▶️ arrow_forward|⏸️ pause_button|⏹️ stop_button|🔇 mute|🔊 loud_sound|🔔 bell|🔕 no_bell|#️⃣ hash|*️⃣ asterisk|0️⃣ zero|1️⃣ one|2️⃣ two|3️⃣ three|🔟 keycap_ten|🅰️ a|🅱️ b|ℹ️ information_source|Ⓜ️ m",
  flags:
    "🏁 checkered_flag|🚩 triangular_flag_on_post|🎌 crossed_flags|🏴 black_flag|🏳️ white_flag|🏳️‍🌈 rainbow_flag|🏳️‍⚧️ transgender_flag|🏴‍☠️ pirate_flag|🇫🇷 flag_fr|🇧🇪 flag_be|🇨🇭 flag_ch|🇨🇦 flag_ca|🇱🇺 flag_lu|🇲🇨 flag_mc|🇩🇪 flag_de|🇪🇸 flag_es|🇮🇹 flag_it|🇵🇹 flag_pt|🇬🇧 flag_gb|🇮🇪 flag_ie|🇳🇱 flag_nl|🇸🇪 flag_se|🇳🇴 flag_no|🇩🇰 flag_dk|🇫🇮 flag_fi|🇵🇱 flag_pl|🇺🇦 flag_ua|🇬🇷 flag_gr|🇺🇸 flag_us|🇲🇽 flag_mx|🇧🇷 flag_br|🇦🇷 flag_ar|🇯🇵 flag_jp|🇰🇷 flag_kr|🇨🇳 flag_cn|🇮🇳 flag_in|🇲🇦 flag_ma|🇩🇿 flag_dz|🇹🇳 flag_tn|🇸🇳 flag_sn|🇨🇮 flag_ci|🇪🇺 flag_eu",
};

export const UNICODE_EMOJIS: UnicodeEmoji[] = (Object.keys(RAW) as EmojiCategoryId[]).flatMap((category) =>
  RAW[category].split("|").map((entry) => {
    const sp = entry.indexOf(" ");
    const char = entry.slice(0, sp);
    const [name, ...aliases] = entry.slice(sp + 1).split(",");
    return { char, name, aliases, category };
  }),
);

const byName = new Map<string, UnicodeEmoji>();
for (const e of UNICODE_EMOJIS) {
  byName.set(e.name, e);
  for (const a of e.aliases) byName.set(a, e);
}
const byChar = new Map(UNICODE_EMOJIS.map((e) => [e.char, e]));

export function emojiByName(name: string): UnicodeEmoji | undefined {
  return byName.get(name);
}
export function emojiByChar(char: string): UnicodeEmoji | undefined {
  return byChar.get(char);
}

let french: Map<string, string[]> | null = null;
/** Mots français d'un emoji, préparés à la première recherche. */
function wordsOf(char: string): string[] {
  french ??= new Map(
    EMOJI_FR.split("|").map((e) => {
      const sp = e.indexOf(" ");
      return [e.slice(0, sp), e.slice(sp + 1).split(",")];
    }),
  );
  return french.get(char) ?? [];
}

const plain = (t: string) =>
  t
    .toLowerCase()
    .replace(/œ/g, "oe")
    .normalize("NFD")
    .replace(/\p{M}/gu, "");

/** Recherche par nom court (:heart:) ou par mot français : le nom exact d'abord, puis le début, puis le reste. */
export function searchEmojis(q: string, limit = 60): UnicodeEmoji[] {
  const s = plain(q.replace(/^:/, "").replace(/:$/, "")).trim();
  if (!s) return [];
  const words = s.replace(/[^a-z0-9]+/g, " ");
  const rank = (e: UnicodeEmoji): number => {
    const names = [e.name, ...e.aliases];
    const fr = wordsOf(e.char);
    if (names.includes(s) || fr[0] === words) return 0;
    if (names.some((n) => n.startsWith(s)) || fr[0]?.startsWith(words)) return 1;
    if (fr.includes(words)) return 2;
    if (fr.some((w) => w.startsWith(words))) return 3;
    return names.some((n) => n.includes(s)) || (words.length > 2 && fr.some((w) => w.includes(words))) ? 4 : 5;
  };
  return UNICODE_EMOJIS.map((e) => [rank(e), e] as const)
    .filter(([r]) => r < 5)
    .sort((a, b) => a[0] - b[0])
    .slice(0, limit)
    .map(([, e]) => e);
}

// Emojis récents : gardés dans le coffre avec les réglages, jamais en clair sur le disque.
const DEFAULT_RECENT = ["👍", "❤️", "😂", "✅", "🔥", "😭", "👀", "🎉", "😮", "🙏", "💯", "😎"];

export function getRecentEmojis(): string[] {
  const list = core.settings?.recentEmojis ?? [];
  return [...list, ...DEFAULT_RECENT.filter((e) => !list.includes(e))].slice(0, 27);
}

/** Clé d'un emoji récent : caractère Unicode ou « c:<id> » pour un emoji personnalisé. */
export function pushRecentEmoji(key: string): void {
  const list = core.settings?.recentEmojis ?? [];
  if (list[0] !== key) void core.setSettings({ recentEmojis: [key, ...list.filter((e) => e !== key)].slice(0, 27) });
}
