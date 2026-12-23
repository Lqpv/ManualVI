// ManualVI.exe: the user's own liveries. A car's "Mystery Paint Job" (the one item of the garage's "Willie's
// Creations" row) is a full-colour picture, 2048x2048, laid out over the car's unfolded body. This file knows,
// for each car, where that picture's pieces are in the game's texture database (GTA VI Xbox 1.0.2.1), reads
// the game's own picture as a guide, and keeps the user's:
//   %LOCALAPPDATA%\ManualVI\liveries\<CAR>.png          the user's picture
//   ...\liveries\cache\<CAR>.rgba, list.txt            what the mod reads (src\manual_gearbox\livery.rs)
// Copyright (c) 2026 Lqpv, see LICENSE.

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;

namespace ManualVI
{
    class LiveryCar
    {
        public string Name;
        public uint Mod;
        public int File;
        // The picture's four pieces in the database file (its small mips, then the 512, 1024 and 2048 ones):
        // file offset, compressed bytes, unpacked bytes, and the place in the texture.
        public long[] Offset;
        public int[] Packed, Size, Place;
        // The look that draws the picture, the picture's own name in the database, and the look's stock mask.
        public uint Look;
        public ulong Picture, Mask;

        // A car put in the game by Czft: its title, its model's file, and the game car whose livery it wears.
        // (A game car that Czft replaced has only the model's file.)
        public string Title, Model, Donor;
        // For a new car of Czft's: the game car's own livery item (the picture is shared with it).
        public uint Shared;

        public string Shown { get { return Title ?? Name.Substring(0, 1) + Name.Substring(1).ToLowerInvariant().Replace('_', ' '); } }
        // Its picture in the game's files is the kind the app can read (the smaller of the two kinds).
        public bool Small { get { long n = 0; foreach (int s in Size) n += s; return n == Liveries.TexSize; } }
    }

    static class Liveries
    {
        // The sheet's side, and the texture's bytes (BC1, ten mips, in 64 KB tiles).
        public const int S = 2048, TexSize = 0x2b0000;
        static readonly string[] Files = { "ttdb_vehicles_loose_0_1.ttpf", "ttdb_vehicles_loose_1_1.ttpf", "ttdb_vehicles.ttpf" };
        // car, its livery's mod, database file, pieces (offset:compressed:unpacked:place). A picture starts where
        // its first piece starts (the database's position field has low bits that are not part of the address:
        // read as one, 36 of these pictures came out with their 4 KB cells out of place).
        static readonly string[] Table = {
            "COQUETTE4 a595c61f 1 251d5600:12d00:20000:0 251e8300:30800:40000:131072 25218b00:a6500:100000:393216 252bf000:21f400:400000:1441792",
            "DORADO 4718fba1 1 ab33b00:12300:20000:0 ab45e00:2e800:40000:131072 ab74600:a0000:100000:393216 ac14600:21aa00:400000:1441792",
            "LANDSTALKER2 bdce273c 1 1eeb0700:11800:20000:0 1eec1f00:2b800:40000:131072 1eeed700:91d00:100000:393216 1ef7f400:1e3a00:400000:1441792",
            "SULTAN 5fc83147 1 f029800:10b00:20000:0 f03a300:2b300:40000:131072 f065600:98600:100000:393216 f0fdc00:211a00:400000:1441792",
            "SUNGRAZER 5dd1d5c2 1 246b5d00:12700:20000:0 246c8400:2f100:40000:131072 246f7500:a4b00:100000:393216 2479c000:240900:400000:1441792",
            "TOROS dc7b4394 0 27aa2500:12700:20000:0 27ab4c00:30d00:40000:131072 27ae5900:ab700:100000:393216 27b91000:249000:400000:1441792",
            "ZORRUSSO 6ce3d948 1 1a0c8800:13a00:20000:0 1a0dc200:35900:40000:131072 1a111b00:c1900:100000:393216 1a1d3400:29e700:400000:1441792",
            "AKANE 8eabb35f 0 1acc5e00:7800:10000:0 1accd600:11200:20000:65536 1acde800:34e00:80000:196608 1ad13600:a5500:200000:720896",
            "ALEUTIAN 9013821f 0 23f2b500:6300:10000:0 23f31800:d600:20000:65536 23f3ee00:2a200:80000:196608 23f69000:88700:200000:720896",
            "ALLANDER 8585dd0e 0 5c6cf00:7300:10000:0 5c74200:10c00:20000:65536 5c84e00:35300:80000:196608 5cba100:a3500:200000:720896",
            "ANIMUS 0cb5bcdc 0 ad57000:7a00:10000:0 ad5ea00:12000:20000:65536 ad70a00:3cf00:80000:196608 adad900:d2100:200000:720896",
            "ARCTURUS 63e61ef0 0 19bb1d00:6700:10000:0 19bb8400:eb00:20000:65536 19bc6f00:2ed00:80000:196608 19bf5c00:93700:200000:720896",
            "ASTEROPE2 97cb8192 1 217a1200:8100:10000:0 217a9300:14000:20000:65536 217bd300:42900:80000:196608 217ffc00:d7900:200000:720896",
            "ASTRON 4cc447de 0 f8fc00:6800:10000:0 f96400:ef00:20000:65536 fa5300:31000:80000:196608 fd6300:9f800:200000:720896",
            "BALLER2 19133674 0 531d300:8400:10000:0 5325700:15100:20000:65536 533a800:48d00:80000:196608 5383500:f6d00:200000:720896",
            "BALLER8 6c36f776 1 16e9a100:7f00:10000:0 16ea2000:12200:20000:65536 16eb4200:36600:80000:196608 16eea800:9e100:200000:720896",
            "BANDITO 701b40ab 0 301f8c00:7900:10000:0 30200500:12d00:20000:65536 30213200:40e00:80000:196608 30254000:d7300:200000:720896",
            "BANSHEE a7bc3e1a 0 93f9e00:8800:10000:0 9402600:15100:20000:65536 9417700:47d00:80000:196608 945f400:f1c00:200000:720896",
            "BFINJECTION4 8b2978d3 1 2b222600:6a00:10000:0 2b229000:f600:20000:65536 2b238600:31600:80000:196608 2b269c00:9aa00:200000:720896",
            "BISON1800 97c774a1 1 2264ad00:7d00:10000:0 22652a00:12600:20000:65536 22665000:3d400:80000:196608 226a2400:c9c00:200000:720896",
            "BISON3800 8e18c349 1 295c900:5f00:10000:0 2962800:f800:20000:65536 2972000:3bb00:80000:196608 29adb00:eaf00:200000:720896",
            "BISON4 dfdfdb58 1 1cc73c00:5100:10000:0 1cc78d00:c100:20000:65536 1cc84e00:28200:80000:196608 1ccad000:85a00:200000:720896",
            "BISON 76a58b29 0 31417c00:7200:10000:0 3141ee00:10800:20000:65536 3142f600:35a00:80000:196608 31465000:ae500:200000:720896",
            "BLISTA2 b11506fd 1 2bc07a00:6300:10000:0 2bc0dd00:dd00:20000:65536 2bc1ba00:2bd00:80000:196608 2bc47700:85300:200000:720896",
            "BUCCANEER 1dc5a893 0 1a6ad500:6a00:10000:0 1a6b3f00:e500:20000:65536 1a6c2400:2cc00:80000:196608 1a6ef000:88900:200000:720896",
            "BUFFALO cc0a0cdf 0 1d48c500:7100:10000:0 1d493600:10300:20000:65536 1d4a3900:34700:80000:196608 1d4d8000:ab000:200000:720896",
            "BURRITO 8092b18f 0 2e659900:7e00:10000:0 2e661700:13700:20000:65536 2e674e00:41e00:80000:196608 2e6b6c00:e1000:200000:720896",
            "CARACARA4X4 c540dbee 1 693b900:7800:10000:0 6943100:11100:20000:65536 6954200:36200:80000:196608 698a400:abd00:200000:720896",
            "CARBONIZZARE 1e250800 0 26c90800:7300:10000:0 26c97b00:f700:20000:65536 26ca7200:2ce00:80000:196608 26cd4000:7fd00:200000:720896",
            "CHAVOSXS 1d45008e 0 31b34400:7400:10000:0 31b3b800:10b00:20000:65536 31b4c300:35500:80000:196608 31b81800:a6f00:200000:720896",
            "COMET7 b1694698 1 1e513b00:8000:10000:0 1e51bb00:14600:20000:65536 1e530100:46800:80000:196608 1e576900:ef300:200000:720896",
            "COMETRETRO c35b569e 1 22167300:6e00:10000:0 2216e100:eb00:20000:65536 2217cc00:2c400:80000:196608 221a9000:7be00:200000:720896",
            "CONTENDER 717a3ae0 1 15092900:5800:10000:0 15098100:ba00:20000:65536 150a3b00:23c00:80000:196608 150c7700:6f100:200000:720896",
            "COQUETTE 2db439c7 1 34f20d00:6500:10000:0 34f27200:f000:20000:65536 34f36200:30300:80000:196608 34f66500:98700:200000:720896",
            "CRAWLER 25c5228a 1 3372c900:6b00:10000:0 33733400:fa00:20000:65536 33742e00:32200:80000:196608 33775000:9c000:200000:720896",
            "DECLASSE500 d5379414 0 26d53d00:6a00:10000:0 26d5a700:ff00:20000:65536 26d6a600:35a00:80000:196608 26da0000:b5100:200000:720896",
            "DEVIANT 9c4448ba 0 1c9cd900:7700:10000:0 1c9d5000:11c00:20000:65536 1c9e6c00:3a800:80000:196608 1ca21400:bc300:200000:720896",
            "DOMINATOR9 d1025cc9 0 674ee00:7700:10000:0 6756500:10f00:20000:65536 6767400:33c00:80000:196608 679b000:9b000:200000:720896",
            "DOMINATORBUGGY 817e3dda 1 295d6700:6400:10000:0 295dcb00:e600:20000:65536 295eb100:2f600:80000:196608 2961a700:a3100:200000:720896",
            "DOMINATORCLASSIC 859391ed 1 29ea6100:7200:10000:0 29ead300:ff00:20000:65536 29ebd200:31e00:80000:196608 29eef000:98d00:200000:720896",
            "DRAFTER 5f4a864b 1 b532e00:8700:10000:0 b53b500:15b00:20000:65536 b551000:4b400:80000:196608 b59c400:102400:200000:720896",
            "DUBSTA d9cdb6b4 0 2a65d500:7c00:10000:0 2a665100:12000:20000:65536 2a677100:38f00:80000:196608 2a6b0000:b4000:200000:720896",
            "EMPEROR c589e3fe 1 af3cb00:5e00:10000:0 af42900:d100:20000:65536 af4fa00:28e00:80000:196608 af78800:7e800:200000:720896",
            "FEROCI 171a5945 1 299e3300:7300:10000:0 299ea600:10200:20000:65536 299fa800:30e00:80000:196608 29a2b600:8b200:200000:720896",
            "FR36 c19b2479 0 b93a500:6b00:10000:0 b941000:ef00:20000:65536 b94ff00:30100:80000:196608 b980000:9b900:200000:720896",
            "FURIA 8228803c 1 20980b00:8200:10000:0 20988d00:13800:20000:65536 2099c500:40b00:80000:196608 209dd000:cf100:200000:720896",
            "GANADO 188b5946 0 eae1400:5800:10000:0 eae6c00:cd00:20000:65536 eaf3900:2c700:80000:196608 eb20000:9c500:200000:720896",
            "GAUNTLET4 26584bd6 0 1694bc00:8600:10000:0 16954200:13e00:20000:65536 16968000:42000:80000:196608 169aa000:d5000:200000:720896",
            "GAUNTLET5 a355c201 1 fd59800:6f00:10000:0 fd60700:11c00:20000:65536 fd72300:40900:80000:196608 fdb2c00:eb200:200000:720896",
            "GRANGER cbb943e6 1 18e1e900:7500:10000:0 18e25e00:12200:20000:65536 18e38000:3f800:80000:196608 18e77800:e1200:200000:720896",
            "GRESLEYXT 89ce8a98 0 30815700:6c00:10000:0 3081c300:f400:20000:65536 3082b700:31900:80000:196608 3085d000:9e000:200000:720896",
            "GRETA 1d7f6002 0 153d7d00:8200:10000:0 153dff00:13000:20000:65536 153f2f00:3c500:80000:196608 1542f400:ba200:200000:720896",
            "GROWLER 1e20576c 1 2a1b0500:8400:10000:0 2a1b8900:14100:20000:65536 2a1cca00:3f700:80000:196608 2a20c100:c0f00:200000:720896",
            "HELLION 197eed57 0 14efee00:7d00:10000:0 14f06b00:12000:20000:65536 14f18b00:39800:80000:196608 14f52300:b6800:200000:720896",
            "HERMES 1b22b0b6 1 1ffa3a00:6f00:10000:0 1ffaa900:11e00:20000:65536 1ffbc700:3e900:80000:196608 1fffb000:d4200:200000:720896",
            "HUSTLER da9a595e 0 ec65000:8600:10000:0 ec6d600:15c00:20000:65536 ec83200:4b500:80000:196608 ecce700:fc100:200000:720896",
            "INFERNUS2 afddad69 0 3696600:6b00:10000:0 369d100:fe00:20000:65536 36acf00:32100:80000:196608 36df000:91600:200000:720896",
            "INTRUDER ea6f39b8 0 1c307900:7f00:10000:0 1c30f800:12000:20000:65536 1c321800:37100:80000:196608 1c358900:a7800:200000:720896",
            "ITALIRSX c02b84f6 0 c4dbc00:8b00:10000:0 c4e4700:14d00:20000:65536 c4f9400:44200:80000:196608 c53d600:daa00:200000:720896",
            "JUBILEE 344fece6 1 2eda2c00:6e00:10000:0 2eda9a00:10500:20000:65536 2edb9f00:37100:80000:196608 2edf1000:b3500:200000:720896",
            "JUGULAR 8e1b076f 0 125f1000:8000:10000:0 125f9000:13c00:20000:65536 1260cc00:42400:80000:196608 1264f000:dc000:200000:720896",
            "LASSO 5ee6edf7 0 186cc00:7900:10000:0 1874500:13000:20000:65536 1887500:41b00:80000:196608 18c9000:d6700:200000:720896",
            "LOWLINE 74ebb337 0 11bb3500:7000:10000:0 11bba500:11900:20000:65536 11bcbe00:3e200:80000:196608 11c0a000:d7400:200000:720896",
            "MANANA 4566fda7 1 19db6200:6f00:10000:0 19dbd100:10400:20000:65536 19dcd500:35b00:80000:196608 19e03000:af800:200000:720896",
            "MERITLX 6436ac7e 0 f173700:6b00:10000:0 f17a200:e300:20000:65536 f188500:2ab00:80000:196608 f1b3000:7b600:200000:720896",
            "MINIVAN 535b8d00 1 2556f400:8300:10000:0 25577700:14b00:20000:65536 2558c200:45a00:80000:196608 255d1c00:e3800:200000:720896",
            "MONTAGNEPU 4686b2f0 1 65f7a00:8a00:10000:0 6600400:16400:20000:65536 6616800:4e800:80000:196608 6665000:10c900:200000:720896",
            "MONTAGNEXL a79f9d7d 0 2d556000:6700:10000:0 2d55c700:e100:20000:65536 2d56a800:2ce00:80000:196608 2d597600:95000:200000:720896",
            "MONTAGNE 71854f49 1 6398300:8400:10000:0 63a0700:14500:20000:65536 63b4c00:43f00:80000:196608 63f8b00:e2000:200000:720896",
            "NEON 67f8849a 1 19beb600:8a00:10000:0 19bf4000:13e00:20000:65536 19c07e00:3dd00:80000:196608 19c45b00:bce00:200000:720896",
            "PARAGON efbe7de3 0 9752200:7700:10000:0 9759900:10d00:20000:65536 976a600:35a00:80000:196608 97a0000:ab500:200000:720896",
            "PENUMBRAFF d178516a 0 c7d1d00:6900:10000:0 c7d8600:eb00:20000:65536 c7e7100:2ef00:80000:196608 c816000:94500:200000:720896",
            "PENUMBRA 90020c47 1 b13a800:8200:10000:0 b142a00:14900:20000:65536 b157300:46d00:80000:196608 b19e000:f1f00:200000:720896",
            "PHOENIX 85f4faf8 0 a2cd500:7000:10000:0 a2d4500:10900:20000:65536 a2e4e00:38600:80000:196608 a31d400:c2400:200000:720896",
            "PICADOR 13b6f780 0 2925be00:5300:10000:0 29261100:c600:20000:65536 2926d700:2ac00:80000:196608 29298300:95d00:200000:720896",
            "PRIMO 4cb938e0 1 1859500:7a00:10000:0 1860f00:11000:20000:65536 1871f00:33100:80000:196608 18a5000:97400:200000:720896",
            "RAIDEN d6e34573 1 2248cd00:7900:10000:0 22494600:12300:20000:65536 224a6900:3c700:80000:196608 224e3000:c5400:200000:720896",
            "RANCHER dc194a6c 1 a789400:7000:10000:0 a790400:10000:20000:65536 a7a0400:35700:80000:196608 a7d5b00:b6900:200000:720896",
            "REBEL 225efd4c 0 1c24d100:5100:10000:0 1c252200:b000:20000:65536 1c25d200:24400:80000:196608 1c281600:7c100:200000:720896",
            "REBLAGTS 3e95e676 0 2ac79c00:7100:10000:0 2ac80d00:10700:20000:65536 2ac91400:34700:80000:196608 2acc5b00:a4800:200000:720896",
            "RECLAIMER 88b3a27f 0 10d2d00:7600:10000:0 10da300:10b00:20000:65536 10eae00:33200:80000:196608 111e000:99500:200000:720896",
            "RIATACLASSIC 9f594322 0 2dd10500:7d00:10000:0 2dd18200:12900:20000:65536 2dd2ab00:3c700:80000:196608 2dd67200:c1d00:200000:720896",
            "RUINER 30b08d99 1 2d92300:6c00:10000:0 2d98f00:f400:20000:65536 2da8300:31300:80000:196608 2dd9600:a0c00:200000:720896",
            "SANDKING_4DR 28974e68 0 142e7000:7700:10000:0 142ee700:11900:20000:65536 14300000:3b000:80000:196608 1433b000:c9000:200000:720896",
            "SCHAFTER3 e9c03295 0 1b48300:6a00:10000:0 1b4ed00:ca00:20000:65536 1b5b700:23900:80000:196608 1b7f000:66100:200000:720896",
            "SCHUTZEN 095ce2b8 1 326f7800:5e00:10000:0 326fd600:c400:20000:65536 32709a00:25000:80000:196608 3272ea00:6e700:200000:720896",
            "SHIFTER ed555865 1 230d600:7500:10000:0 2314b00:11400:20000:65536 2325f00:38100:80000:196608 235e000:b9a00:200000:720896",
            "SLAMVAN 6d07fb43 0 29602b00:7700:10000:0 2960a200:11700:20000:65536 2961b900:37300:80000:196608 29652c00:a8400:200000:720896",
            "STALLION 109abf42 1 60cab00:6f00:10000:0 60d1a00:fe00:20000:65536 60e1800:32800:80000:196608 6114000:9e000:200000:720896",
            "STANIERG2 6c182936 0 802fe00:8900:10000:0 8038700:15e00:20000:65536 804e500:4b700:80000:196608 8099c00:feb00:200000:720896",
            "SUGOI d74bdd50 1 1dce4e00:7d00:10000:0 1dcecb00:13100:20000:65536 1dcffc00:40400:80000:196608 1dd40000:d1f00:200000:720896",
            "TAILGATER2 834a6266 1 2d814800:8400:10000:0 2d81cc00:14300:20000:65536 2d830f00:42b00:80000:196608 2d873a00:d1600:200000:720896",
            "TEMPESTA d0b1789d 1 53cf200:6200:10000:0 53d5400:d100:20000:65536 53e2500:28b00:80000:196608 540b000:82000:200000:720896",
            "THRAX b46c5f5e 1 1fe20b00:7200:10000:0 1fe27d00:f900:20000:65536 1fe37600:31a00:80000:196608 1fe69000:9cc00:200000:720896",
            "TRANSGRESSOR 33423ecd 1 23a25300:6500:10000:0 23a2b800:e600:20000:65536 23a39e00:2ee00:80000:196608 23a68c00:a1800:200000:720896",
            "TULIP2 9575ad15 0 1e82fe00:8400:10000:0 1e838200:13900:20000:65536 1e84bb00:40a00:80000:196608 1e88c500:d3400:200000:720896",
            "TULIP 95ac42bd 1 1aee2100:7600:10000:0 1aee9700:10900:20000:65536 1aefa000:33b00:80000:196608 1af2db00:a2500:200000:720896",
            "VAMOS b44875f6 0 1d108200:5800:10000:0 1d10da00:bd00:20000:65536 1d119700:23b00:80000:196608 1d13d200:74e00:200000:720896",
            "VECTRE 59b09a36 0 242fa700:8500:10000:0 24302c00:15200:20000:65536 24317e00:48d00:80000:196608 24360b00:f7500:200000:720896",
            "VSTR 3d629bbd 0 287edb00:8800:10000:0 287f6300:14000:20000:65536 2880a300:3ed00:80000:196608 28849000:b8300:200000:720896",
            "WILLARD bf5abd68 1 2c8ace00:7400:10000:0 2c8b4200:11700:20000:65536 2c8c5900:3aa00:80000:196608 2c900300:c8e00:200000:720896",
            "WINDSOR2 8cde38cc 0 19d8c700:6500:10000:0 19d92c00:d500:20000:65536 19da0100:27600:80000:196608 19dc7700:70c00:200000:720896",
            "WOODLAND 374d36c7 1 27c06f00:5a00:10000:0 27c0c900:cb00:20000:65536 27c19400:2a400:80000:196608 27c43800:8d800:200000:720896",
            "WYMANKITCAR 1d446676 1 2e712a00:7d00:10000:0 2e71a700:12400:20000:65536 2e72cb00:39e00:80000:196608 2e766900:b4000:200000:720896",
            "XLS 2939fa1c 0 e403f00:6100:10000:0 e40a000:d400:20000:65536 e417400:28f00:80000:196608 e440300:7ed00:200000:720896",
            "YOSEMITE1500 c0ce5eb6 0 2d04b600:6d00:10000:0 2d052300:10100:20000:65536 2d062400:33c00:80000:196608 2d096000:9de00:200000:720896",
            "YOUGA2 6fa91c33 0 30e2fe00:5500:10000:0 30e35300:b800:20000:65536 30e40b00:23a00:80000:196608 30e64500:6d100:200000:720896",
            "ZION2 ad4ed9ec 0 315a3f00:6f00:10000:0 315aae00:ec00:20000:65536 315b9a00:2be00:80000:196608 315e5800:81300:200000:720896",
        };

        // car, its livery's look, the picture's name, and the look's mask where it is not the usual one. (The
        // usual mask is a plain texture that lets the picture cover the whole car.)
        const ulong UsualMask = 0xaf7fe166c575ae7aUL;
        static readonly string[] LookTable = {
            "AKANE 04f69e81 842fe577604e4190",
            "ALEUTIAN 3c93a24d aff6e58703778d80",
            "ALLANDER e9344877 1a8a6bd954533508",
            "ANIMUS 86383495 33014d8a3e358980",
            "ARCTURUS df8b088f 7d2a50ca984c142a",
            "ASTEROPE2 ab4ddea2 9bd2ddfa399dda23",
            "ASTRON 8073858f 0472e46e29c4664c",
            "BALLER2 b31c76c0 18dfcd101753e6ce",
            "BALLER8 d98ca8a3 6732133ce1aa0d19",
            "BANDITO 7715a462 f377894669b680dc",
            "BANSHEE 27181a5b 2b7cc4f48c17a7ea",
            "BFINJECTION4 78c089dc c931d42301b43b71",
            "BISON 5c228d00 fba7bcd54976eb2c",
            "BISON1800 da96c416 a156bdde4ccf3383",
            "BISON3800 c54c091e 0d86eed1af18388d 49a2cb31ebba774b",
            "BISON4 ca9851b9 8664129920f640c9",
            "BLISTA2 de5cb68e cc97b041ca7f1f11",
            "BUCCANEER 268aaa50 8153c9e2c39495e6",
            "BUFFALO 89f39f75 8e9420e8cf173c08",
            "BURRITO 07b1420b ebbe5ded125c742a",
            "CARACARA4X4 6223225f 1ec1ab188595fe41",
            "CARBONIZZARE fa74c47b bfc9412e1cb1c648",
            "CHAVOSXS 5bd3fdf2 fdf4cf90b43fef10",
            "COMET7 639c6fb6 8e07a57321a13da5",
            "COMETRETRO 4386fccc 9f940b3bdbd45d07",
            "CONTENDER 5d6a7555 5e70c3bb7e759179",
            "COQUETTE e7c12748 ffa3ce3220da5387",
            "CRAWLER d7de2003 f54f1751c60f7e1f",
            "DECLASSE500 3a481cea bfd1636afb11bb9e",
            "DEVIANT 9846764c 8d46955858189830",
            "DOMINATOR9 49631748 1e75adeec849b9a8",
            "DOMINATORBUGGY 4953a097 bdf2af849a721095",
            "DOMINATORCLASSIC 782b2462 c225f254eec723d9",
            "DRAFTER 2d98fae6 34d556dfbeaf6b67",
            "DUBSTA a80bf567 d45f7d89c2f09154",
            "EMPEROR 45af6121 3311d986450c8eef",
            "FEROCI 0279c2c9 bf6222e86a3f5cab",
            "FR36 7c9b7c5b 37609c199b9c79bc",
            "FURIA e6011556 97bea2891f311b9f",
            "GANADO 2a40b809 464f08a092131088",
            "GAUNTLET4 3809d4ce 6af94b3e9b0f3a06",
            "GAUNTLET5 cf320b7b 48c6a59e6c34f163",
            "GRANGER 1e8617ea 7211621723635f41",
            "GRESLEYXT d6402e61 f6ca6d1b4fbefefa",
            "GRETA b13d0a2f 657943fc58fed1fa",
            "GROWLER ec6053a3 c37f47c23f4babd7",
            "HELLION df837425 6478b2c5e818fd90",
            "HERMES cc9e1033 95e66d13a53b4325",
            "HUSTLER 341426a0 46c8c2460e26f2d4",
            "INFERNUS2 d24311a7 102c8ffe61861974",
            "INTRUDER d5d3f586 8a8e1522163fb986 7b5f912e1535d135",
            "ITALIRSX f7f422e1 3ba1312525e38f20",
            "JUBILEE fd21fd94 de04467493b82de9",
            "JUGULAR bae1cad4 58ab2df27daa65a6",
            "LASSO 8a64a9cd 06b9bc25a2217ca8",
            "LOWLINE faf6e861 564b81b0f88b57b4",
            "MANANA 032ccaa6 76659f611264734d",
            "MERITLX 79f4fc51 489169553438a762",
            "MINIVAN bbc0a5e3 abc94fd690838a01",
            "MONTAGNE cd4e9ba3 1d705016eb42a431",
            "MONTAGNEPU c8c38121 1df95675127bfb49",
            "MONTAGNEXL 71d586a5 e554c71fe964290c",
            "NEON 2c7f3f8b 76367b5e91a14233",
            "PARAGON b79c5bf8 2c41509d25fc912a",
            "PENUMBRA 424ea470 3395dd94a21faaf5",
            "PENUMBRAFF a24f500c 3c2396c00d96f488",
            "PHOENIX 207dfdf8 30427cff3c027204",
            "PICADOR aff1e1c9 ce87b656ec1a8e2a",
            "PRIMO 523937bc 088b92763a41996b",
            "RAIDEN 3ab395c7 a106d8be018c1cf9",
            "RANCHER 694da68b 30f72409715ffb3b",
            "REBEL 1a417393 8a6c5516531b58b2",
            "REBLAGTS 44b605fc d71f5ce9caf2a356",
            "RECLAIMER 6ae8222f 0487435d7ef3b1ca",
            "RIATACLASSIC 26ffa164 e8d33cfba8bdb876",
            "RUINER 9e01fa83 0eb49f115b580251",
            "SANDKING_4DR b98127bd 6159af75c2fc2930",
            "SCHAFTER3 8b361fb3 0824ab4d92ff9274",
            "SCHUTZEN 6d700f6e eeff81da138016e5",
            "SHIFTER 7ee2690c 0bb12aeb932461af",
            "SLAMVAN 97848a22 d06a809666ff97a2",
            "STALLION bd564417 1ccd5d82fdf7cddb",
            "STANIERG2 10dc0733 247663dc635e8bea",
            "SUGOI b156695b 8be682b685fc5acf",
            "TAILGATER2 4b30d3ff d699c36fb66c78ad",
            "TEMPESTA 31840f1b 19db9409613eeba5",
            "THRAX 24f57f32 957be72f56d7a395",
            "TRANSGRESSOR d142ffac a5e736c02e32ff95",
            "TULIP abe711fb 7d256991f9547dfb",
            "TULIP2 4beaf1a3 94e3bbdb08f642be",
            "VAMOS 5ecea8fa 8db92192d6e46296",
            "VECTRE 238907a1 b115c49fc3e23134",
            "VSTR 48f01096 c9e3d6726f5b7912",
            "WILLARD a96cfe05 d14c5a9731be0a91",
            "WINDSOR2 12f31354 7e5c9c62dedde546",
            "WOODLAND 0bda5a33 b435e73887229363",
            "WYMANKITCAR d9e9122d dd05256f5c601fdf",
            "XLS 15b7a229 4391d3a02a39e95e",
            "YOSEMITE1500 ddbb59c9 e31fee214562505c",
            "YOUGA2 3448a407 f9c5d2b0929957d0",
            "ZION2 39483f86 fc189e9f8bcde0ee",
            "COQUETTE4 6ed51b1a ab5fa2ad920f431f",
            "DORADO 4c231dc9 31a72ff45327ab09",
            "LANDSTALKER2 6b8d0d26 90d2975837c96f95",
            "SULTAN 2047b548 45eea8864df5c2f1",
            "SUNGRAZER a71b5904 a7fcceab3c7bea91",
            "TOROS 395a36bb c32fbcc9ecc3c422",
            "ZORRUSSO dafe6a4b 77e6806003401e51",
        };

        // Cars Czft put in the runner: a new car (a folder of mods\carloader\new, with its car.txt) is a car of its
        // own here, wearing its game car's livery; a replaced game car only shows Czft's model in the editor.
        static List<string> czftDirs = new List<string>();
        static string czftSeen = "";
        // New cars whose game car has no livery the app can make: title and game car.
        public static readonly List<string[]> NoLivery = new List<string[]>();

        public static void Scan(List<string> modsDirs)
        {
            var sb = new StringBuilder();
            try
            {
                foreach (string m in modsDirs)
                {
                    string d = Path.Combine(m, "carloader");
                    if (!Directory.Exists(d)) continue;
                    sb.Append(d).Append('|');
                    foreach (string f in Directory.GetFiles(d, "*_hi.zft")) sb.Append(Path.GetFileName(f)).Append('|');
                    string n = Path.Combine(d, "new");
                    if (Directory.Exists(n)) foreach (string c in Directory.GetDirectories(n)) sb.Append(Path.GetFileName(c)).Append(File.GetLastWriteTimeUtc(Path.Combine(c, "car.txt")).Ticks).Append('|');
                }
            }
            catch { }
            if (sb.ToString() == czftSeen) return;
            czftSeen = sb.ToString();
            czftDirs = modsDirs.Select(m => Path.Combine(m, "carloader")).Where(Directory.Exists).ToList();
            cars = null;
            Rewrite();
        }

        static void AddCzft(List<LiveryCar> list)
        {
            NoLivery.Clear();
            var mine = new List<LiveryCar>();
            foreach (string d in czftDirs)
            {
                try
                {
                    foreach (var c in list)
                    {
                        string f = Path.Combine(d, c.Name.ToLowerInvariant() + "_hi.zft");
                        if (c.Model == null && File.Exists(f)) c.Model = f;
                    }
                    string n = Path.Combine(d, "new");
                    if (!Directory.Exists(n)) continue;
                    foreach (string dir in Directory.GetDirectories(n))
                    {
                        string txt = Path.Combine(dir, "car.txt");
                        string[] models = Directory.GetFiles(dir, "*_hi.zft");
                        if (!File.Exists(txt) || models.Length == 0) continue;
                        string donor = null, title = null;
                        foreach (string raw in File.ReadAllLines(txt, Encoding.UTF8))
                        {
                            if (raw.StartsWith("donor=")) donor = raw.Substring(6).Trim();
                            else if (raw.StartsWith("title=")) title = raw.Substring(6).Trim();
                        }
                        string folder = Path.GetFileName(dir);
                        if (string.IsNullOrEmpty(title)) title = folder;
                        var g = donor == null ? null : list.Find(x => x.Name == donor.ToUpperInvariant());
                        if (g == null) { NoLivery.Add(new[] { title, donor ?? "?" }); continue; }
                        var id = new StringBuilder("CZFT_");
                        foreach (char ch in folder.ToUpperInvariant()) id.Append(ch >= 'A' && ch <= 'Z' || ch >= '0' && ch <= '9' ? ch : '_');
                        if (mine.Exists(x => x.Name == id.ToString())) continue;
                        // (Czft gives each of a new car's own things a name of its own: the car's name, a line, and
                        // the game car's name for the thing as eight hex digits.)
                        mine.Add(new LiveryCar { Name = id.ToString(), Title = title, Model = models[0], Donor = g.Name, Mod = Joaat(folder.ToLowerInvariant() + "_" + g.Mod.ToString("x8")), Shared = g.Mod, File = g.File, Offset = g.Offset, Packed = g.Packed,
                            Size = g.Size, Place = g.Place, Look = g.Look, Picture = g.Picture, Mask = g.Mask });
                    }
                }
                catch { }
            }
            list.InsertRange(0, mine);
        }

        static uint Joaat(string s)
        {
            uint h = 0;
            foreach (char c in s) { h += (byte)c; h += h << 10; h ^= h >> 6; }
            h += h << 3; h ^= h >> 11; h += h << 15;
            return h;
        }

        // The game's picture a car's livery replaces (a Czft car's is its game car's).
        static uint PictureOf(LiveryCar c) { return c.Shared != 0 ? c.Shared : c.Mod; }

        // The lists again, when the cars found have changed (a list written before that names things differently).
        public static void Rewrite() { try { if (Directory.Exists(CacheDir)) WriteList(); } catch { } }

        // The cars whose picture the game gets: one for each livery of the game (a Czft car and its game car share
        // one, and so do two Czft cars on the same game car): the one saved last.
        static List<LiveryCar> Active()
        {
            var res = new List<LiveryCar>();
            foreach (var car in Cars)
            {
                string f = Path.Combine(CacheDir, car.Name + ".rgba");
                if (!File.Exists(f)) continue;
                int at = res.FindIndex(x => PictureOf(x) == PictureOf(car));
                if (at < 0) res.Add(car);
                else if (File.GetLastWriteTimeUtc(f) > File.GetLastWriteTimeUtc(Path.Combine(CacheDir, res[at].Name + ".rgba"))) res[at] = car;
            }
            return res;
        }
        // Whether the game shows this car's livery (false when another car on the same game car was saved later).
        public static bool Shows(LiveryCar car) { return Active().Contains(car); }

        static List<LiveryCar> cars;
        public static List<LiveryCar> Cars
        {
            get
            {
                if (cars != null) return cars;
                var list = new List<LiveryCar>();
                foreach (var line in Table)
                {
                    var w = line.Split(' ');
                    int n = w.Length - 3;
                    var c = new LiveryCar { Name = w[0], Mod = Convert.ToUInt32(w[1], 16), File = int.Parse(w[2]), Offset = new long[n], Packed = new int[n], Size = new int[n], Place = new int[n] };
                    for (int i = 0; i < n; i++)
                    {
                        var p = w[3 + i].Split(':');
                        c.Offset[i] = Convert.ToInt64(p[0], 16);
                        c.Packed[i] = Convert.ToInt32(p[1], 16);
                        c.Size[i] = Convert.ToInt32(p[2], 16);
                        c.Place[i] = int.Parse(p[3]);
                    }
                    list.Add(c);
                }
                foreach (var line in LookTable)
                {
                    var w = line.Split(' ');
                    var c = list.Find(x => x.Name == w[0]);
                    if (c == null) continue;
                    c.Look = Convert.ToUInt32(w[1], 16);
                    c.Picture = Convert.ToUInt64(w[2], 16);
                    c.Mask = w.Length > 3 ? Convert.ToUInt64(w[3], 16) : UsualMask;
                }
                AddCzft(list);
                return cars = list;
            }
        }

        public static string Dir { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ManualVI", "liveries"); } }
        public static string CacheDir { get { return Path.Combine(Dir, "cache"); } }
        // A Czft car's picture is drawn on the car's own sheet (see CarPlan.Unfold), not on the game's.
        public static string OwnMarkOf(LiveryCar car) { return Path.Combine(CacheDir, car.Name + ".own"); }
        public static string PngOf(LiveryCar car) { return Path.Combine(Dir, car.Name + ".png"); }
        // The car drawn wearing the livery, for the liveries page (made when the livery is saved with the 3D view on).
        public static string CarPictureOf(LiveryCar car) { return Path.Combine(CacheDir, car.Name + ".car.png"); }
        // Kept beside a sheet that has clear places.
        static string ClearMarkOf(LiveryCar car) { return Path.Combine(CacheDir, car.Name + ".clear"); }
        // Where a car's design is kept (its items, still apart), so it can be opened and changed again.
        public static string DesignDir(LiveryCar car) { return Path.Combine(Dir, "design", car.Name); }
        public static bool Has(LiveryCar car) { return File.Exists(PngOf(car)) && File.Exists(Path.Combine(CacheDir, car.Name + ".rgba")); }
        public static List<LiveryCar> Mine() { return Cars.Where(Has).ToList(); }

        static bool IsGame(string dir)
        {
            try { return !string.IsNullOrEmpty(dir) && File.Exists(Path.Combine(dir, "data", "ttdb", "vehicles", Files[0])); } catch { return false; }
        }

        // The game's folder: the one the user picked here, else the runner's own note of it (game-dir.txt, or
        // a line of one of its settings files that names the game's folder, whatever the runner).
        public static string GameDir(string runner)
        {
            var tries = new List<string> { Path.Combine(Dir, "game.txt") };
            if (!string.IsNullOrEmpty(runner))
            {
                tries.Add(Path.Combine(runner, "game-dir.txt"));
                tries.Add(Path.Combine(runner, "bin", "game-dir.txt"));
                try { tries.Add(Path.Combine(Path.GetDirectoryName(runner.TrimEnd('\\')) ?? runner, "game-dir.txt")); } catch { }
            }
            foreach (var t in tries)
            {
                try
                {
                    if (!File.Exists(t)) continue;
                    string dir = (File.ReadLines(t).FirstOrDefault() ?? "").Trim().Trim('"');
                    if (IsGame(dir)) return dir;
                }
                catch { }
            }
            return Runners.GameDir(runner, IsGame);
        }

        // Keeps a folder the user picked, if it is the game's (the folder itself, or the one above its exe).
        public static bool SetGameDir(string dir)
        {
            if (!IsGame(dir)) return false;
            Directory.CreateDirectory(Dir);
            File.WriteAllText(Path.Combine(Dir, "game.txt"), dir, Encoding.UTF8);
            return true;
        }

        // One piece of the database file, unpacked (a zlib stream).
        static byte[] Chunk(FileStream f, long offset, int packed, int size)
        {
            f.Position = offset + 2;
            var raw = new byte[packed - 2];
            int got = 0;
            while (got < raw.Length) { int r = f.Read(raw, got, raw.Length - got); if (r <= 0) break; got += r; }
            var o = new byte[size];
            using (var z = new DeflateStream(new MemoryStream(raw, 0, got), CompressionMode.Decompress))
            {
                int n = 0;
                while (n < size) { int r = z.Read(o, n, size - n); if (r <= 0) break; n += r; }
                if (n != size) throw new InvalidDataException("a piece of the game's picture is not as expected");
            }
            return o;
        }

        static FileStream Open(LiveryCar car, string game)
        {
            return new FileStream(Path.Combine(game, "data", "ttdb", "vehicles", Files[car.File]), FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
        }

        // The game's own picture for the car (1024x1024, its second mip), or null.
        public static Bitmap Stock(LiveryCar car, string game)
        {
            if (game == null || !car.Small) return null;
            try
            {
                var tex = new byte[TexSize];
                using (var f = Open(car, game))
                    for (int i = 0; i < car.Offset.Length; i++)
                    {
                        byte[] d = Chunk(f, car.Offset[i], car.Packed[i], car.Size[i]);
                        Buffer.BlockCopy(d, 0, tex, car.Place[i], d.Length);
                    }
                return Decode(tex);
            }
            catch { return null; }
        }

        // A block's place in its 64 KB tile (128 x 64 blocks), from the lowest address bit: x0 y0 x1 x2 y1 y2 x3
        // y3 x4 y4 x5 y5 x6.
        static readonly int[] XB = { 1, 4, 8, 64, 256, 1024, 4096 }, YB = { 2, 16, 32, 128, 512, 2048 };
        static int Swizzle(int x, int y)
        {
            int o = 0;
            for (int i = 0; i < 7; i++) if ((x >> i & 1) != 0) o |= XB[i];
            for (int i = 0; i < 6; i++) if ((y >> i & 1) != 0) o |= YB[i];
            return o;
        }

        static int Rgb565(int c)
        {
            int r = c >> 11 & 31, g = c >> 5 & 63, b = c & 31;
            return unchecked((int)0xff000000) | (r << 3 | r >> 2) << 16 | (g << 2 | g >> 4) << 8 | (b << 3 | b >> 2);
        }

        static int Mix(int a, int b, int wa, int wb)
        {
            int o = unchecked((int)0xff000000);
            for (int s = 0; s < 24; s += 8) o |= (((a >> s & 255) * wa + (b >> s & 255) * wb) / (wa + wb)) << s;
            return o;
        }

        // The texture's second mip (at 0x30000: 256 x 256 blocks, two tiles a row) as a picture.
        static Bitmap Decode(byte[] tex)
        {
            const int N = 256, W = N * 4;
            var px = new int[W * W];
            var c = new int[4];
            for (int by = 0; by < N; by++)
                for (int bx = 0; bx < N; bx++)
                {
                    int o = 0x30000 + ((by / 64) * 2 + bx / 128) * 0x10000 + Swizzle(bx % 128, by % 64) * 8;
                    int c0 = tex[o] | tex[o + 1] << 8, c1 = tex[o + 2] | tex[o + 3] << 8;
                    c[0] = Rgb565(c0); c[1] = Rgb565(c1);
                    if (c0 > c1) { c[2] = Mix(c[0], c[1], 2, 1); c[3] = Mix(c[0], c[1], 1, 2); }
                    else { c[2] = Mix(c[0], c[1], 1, 1); c[3] = unchecked((int)0xff000000); }
                    uint bits = BitConverter.ToUInt32(tex, o + 4);
                    for (int i = 0; i < 16; i++) px[(by * 4 + i / 4) * W + bx * 4 + i % 4] = c[bits >> (2 * i) & 3];
                }
            var bmp = new Bitmap(W, W, PixelFormat.Format32bppArgb);
            var data = bmp.LockBits(new Rectangle(0, 0, W, W), ImageLockMode.WriteOnly, PixelFormat.Format32bppArgb);
            Marshal.Copy(px, 0, data.Scan0, px.Length);
            bmp.UnlockBits(data);
            return bmp;
        }

        // Keeps `full` (2048 x 2048) as the car's livery. Returns null, or what went wrong. clear: the sheet's
        // clear places stay clear (the car's own paint shows there); else they are filled.
        // game: for a car whose sheet in the editor is not the game's (a model of Czft's), the picture the game wears.
        public static string Save(LiveryCar car, Bitmap full, bool clear = false, Bitmap game = null)
        {
            try
            {
                Directory.CreateDirectory(CacheDir);
                var rgba = new byte[S * S * 4];
                using (var b = new Bitmap(S, S, PixelFormat.Format32bppArgb))
                {
                    using (var g = Graphics.FromImage(b))
                    {
                        g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                        g.PixelOffsetMode = PixelOffsetMode.Half;
                        g.Clear(clear ? Color.Transparent : Color.Black);
                        g.DrawImage(full, new Rectangle(0, 0, S, S), 0, 0, full.Width, full.Height, GraphicsUnit.Pixel);
                    }
                    string png = PngOf(car), tmpPng = png + ".tmp";
                    b.Save(tmpPng, ImageFormat.Png);
                    if (File.Exists(png)) File.Delete(png);
                    if (game != null) File.WriteAllBytes(OwnMarkOf(car), new byte[0]);
                    else if (File.Exists(OwnMarkOf(car))) File.Delete(OwnMarkOf(car));
                    if (game != null)
                        using (var g = Graphics.FromImage(b))
                        {
                            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                            g.PixelOffsetMode = PixelOffsetMode.Half;
                            g.Clear(clear ? Color.Transparent : Color.Black);
                            g.DrawImage(game, new Rectangle(0, 0, S, S), 0, 0, game.Width, game.Height, GraphicsUnit.Pixel);
                        }
                    var data = b.LockBits(new Rectangle(0, 0, S, S), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
                    Marshal.Copy(data.Scan0, rgba, 0, rgba.Length);
                    b.UnlockBits(data);
                }
                // Blue, green, red in memory: red first for the mod. A sheet with clear pixels is worn over the
                // car's paint (the mod makes its mask from them); a filled one has none.
                bool any = false;
                for (int i = 0; i < rgba.Length; i += 4)
                {
                    byte t = rgba[i]; rgba[i] = rgba[i + 2]; rgba[i + 2] = t;
                    if (!clear) rgba[i + 3] = 255;
                    else if (rgba[i + 3] < 255) any = true;
                }
                string file = Path.Combine(CacheDir, car.Name + ".rgba"), tmp = file + ".tmp";
                File.WriteAllBytes(tmp, rgba);
                if (File.Exists(file)) File.Delete(file);
                File.Move(tmp, file);
                string mark = ClearMarkOf(car);
                if (any) File.WriteAllBytes(mark, new byte[0]);
                else if (File.Exists(mark)) File.Delete(mark);
                WriteList();
                return null;
            }
            catch (Exception ex) { return ex.Message; }
        }

        // The car's livery goes (its picture to the Recycle Bin).
        public static void Remove(LiveryCar car)
        {
            try
            {
                StickerEditor.Recycle(PngOf(car));
                if (File.Exists(CarPictureOf(car))) File.Delete(CarPictureOf(car));
                if (Directory.Exists(DesignDir(car))) Directory.Delete(DesignDir(car), true);
                if (Directory.Exists(CacheDir))
                    foreach (var f in Directory.GetFiles(CacheDir, car.Name + ".*"))
                    {
                        string ext = Path.GetExtension(f);
                        if (Path.GetFileNameWithoutExtension(f) == car.Name && (ext == ".rgba" || ext == ".clear" || ext == ".own")) File.Delete(f);
                    }
                WriteList();
            }
            catch { }
        }

        // The mod's list: a line for each piece of each car that has a picture of the user's.
        static void WriteList()
        {
            var sb = new StringBuilder();
            foreach (var car in Active())
            {
                // (A Czft car's lines twice: under its own name for the item, and under its game car's, which shows
                // the same picture.)
                foreach (uint key in car.Shared != 0 ? new[] { car.Mod, car.Shared } : new[] { car.Mod })
                    for (int i = 0; i < car.Offset.Length; i++)
                        sb.AppendFormat("{0} {1:x8} {2:x} {3:x} {4:x} {5}\n", car.Name, key, car.Offset[i], car.Packed[i], car.Size[i], car.Place[i]);
            }
            WriteMasks();
            string file = Path.Combine(CacheDir, "list.txt"), tmp = file + ".tmp";
            File.WriteAllText(tmp, sb.ToString(), new UTF8Encoding(false));
            if (File.Exists(file)) File.Delete(file);
            File.Move(tmp, file);
        }

        // The masks' list (written before the pictures' list, which the mod looks at first). A sheet with clear
        // places needs a mask: a texture as large as the picture, whose place in the game's files is lent by the
        // picture of another car's "Mystery Paint Job" - a car without a livery of the user's, taken from the
        // end of the list. (That one item of that other car then shows the mask instead of its own picture.)
        static void WriteMasks()
        {
            var sb = new StringBuilder();
            var active = Active();
            var free = Cars.Where(c => c.Picture != 0 && c.Small && c.Donor == null && !active.Exists(a => PictureOf(a) == PictureOf(c))).Reverse().ToList();
            foreach (var car in active)
            {
                if (car.Look == 0 || free.Count == 0) continue;
                if (!File.Exists(ClearMarkOf(car))) continue;
                var lent = free[0];
                free.RemoveAt(0);
                sb.AppendFormat("{0} look {1:x8} {2:x16} {3:x16}\n", car.Name, car.Look, car.Mask, lent.Picture);
                for (int i = 0; i < lent.Offset.Length; i++)
                    sb.AppendFormat("{0} piece {1:x} {2:x} {3:x} {4}\n", car.Name, lent.Offset[i], lent.Packed[i], lent.Size[i], lent.Place[i]);
            }
            string file = Path.Combine(CacheDir, "masks.txt"), tmp = file + ".tmp";
            File.WriteAllText(tmp, sb.ToString(), new UTF8Encoding(false));
            if (File.Exists(file)) File.Delete(file);
            File.Move(tmp, file);
        }

        // A sheet of lettered cells (A1 at the top left to P16): painted on the car, it shows which part of the
        // sheet lands where.
        public static Bitmap Grid()
        {
            var b = new Bitmap(S, S, PixelFormat.Format32bppArgb);
            using (var g = Graphics.FromImage(b))
            using (var f = new Font("Segoe UI", 40f, FontStyle.Bold, GraphicsUnit.Pixel))
            using (var pen = new Pen(Color.White, 4f))
            {
                g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAlias;
                const int C = S / 16;
                var fmt = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
                for (int y = 0; y < 16; y++)
                    for (int x = 0; x < 16; x++)
                    {
                        var r = new Rectangle(x * C, y * C, C, C);
                        using (var br = new SolidBrush(Hsv(x * 22.5f, 0.55f + 0.4f * (y % 2), 0.95f - y * 0.03f))) g.FillRectangle(br, r);
                        g.DrawRectangle(pen, r);
                        using (var br = new SolidBrush(Color.FromArgb(20, 20, 24))) g.DrawString((char)('A' + x) + (y + 1).ToString(), f, br, r, fmt);
                    }
            }
            return b;
        }

        static Color Hsv(float h, float s, float v)
        {
            float c = v * s, x = c * (1 - Math.Abs(h / 60f % 2 - 1)), m = v - c, r = 0, g = 0, b = 0;
            int k = (int)(h / 60f) % 6;
            if (k == 0) { r = c; g = x; } else if (k == 1) { r = x; g = c; } else if (k == 2) { g = c; b = x; }
            else if (k == 3) { g = x; b = c; } else if (k == 4) { r = x; b = c; } else { r = c; b = x; }
            return Color.FromArgb((int)((r + m) * 255), (int)((g + m) * 255), (int)((b + m) * 255));
        }
    }
}
