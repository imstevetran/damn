//! `text.normalize(form)`: Unicode's NFC, NFD, NFKC and NFKD.
//!
//! The tables are made from the Unicode 16 data (Python's `unicodedata`): every
//! character up to U+FFFF but the old Chinese compatibility ones, and the
//! rarer compatibility forms. The same ones are in `dart_runtime.dart`.

use std::collections::HashMap;

/// A character, then the two it is made of (`é`, `e`, the accent).
const TWO: &str = "ÀA\u{300}ÁA\u{301}ÂA\u{302}ÃA\u{303}ÄA\u{308}ÅA\u{30A}ÇC\u{327}ÈE\u{300}ÉE\u{301}ÊE\u{302}ËE\u{308}ÌI\u{300}ÍI\u{301}ÎI\u{302}ÏI\u{308}ÑN\u{303}ÒO\u{300}ÓO\u{301}ÔO\u{302}ÕO\u{303}ÖO\u{308}ÙU\u{300}ÚU\u{301}ÛU\u{302}ÜU\u{308}ÝY\u{301}àa\u{300}áa\u{301}âa\u{302}ãa\u{303}äa\u{308}åa\u{30A}çc\u{327}èe\u{300}ée\u{301}êe\u{302}ëe\u{308}ìi\u{300}íi\u{301}îi\u{302}ïi\u{308}ñn\u{303}òo\u{300}óo\u{301}ôo\u{302}õo\u{303}öo\u{308}ùu\u{300}úu\u{301}ûu\u{302}üu\u{308}ýy\u{301}ÿy\u{308}ĀA\u{304}āa\u{304}ĂA\u{306}ăa\u{306}ĄA\u{328}ąa\u{328}ĆC\u{301}ćc\u{301}ĈC\u{302}ĉc\u{302}ĊC\u{307}ċc\u{307}ČC\u{30C}čc\u{30C}ĎD\u{30C}ďd\u{30C}ĒE\u{304}ēe\u{304}ĔE\u{306}ĕe\u{306}ĖE\u{307}ėe\u{307}ĘE\u{328}ęe\u{328}ĚE\u{30C}ěe\u{30C}ĜG\u{302}ĝg\u{302}ĞG\u{306}ğg\u{306}ĠG\u{307}ġg\u{307}ĢG\u{327}ģg\u{327}ĤH\u{302}ĥh\u{302}ĨI\u{303}ĩi\u{303}ĪI\u{304}īi\u{304}ĬI\u{306}ĭi\u{306}ĮI\u{328}įi\u{328}İI\u{307}ĴJ\u{302}ĵj\u{302}ĶK\u{327}ķk\u{327}ĹL\u{301}ĺl\u{301}ĻL\u{327}ļl\u{327}ĽL\u{30C}ľl\u{30C}ŃN\u{301}ńn\u{301}ŅN\u{327}ņn\u{327}ŇN\u{30C}ňn\u{30C}ŌO\u{304}ōo\u{304}ŎO\u{306}ŏo\u{306}ŐO\u{30B}őo\u{30B}ŔR\u{301}ŕr\u{301}ŖR\u{327}ŗr\u{327}ŘR\u{30C}řr\u{30C}ŚS\u{301}śs\u{301}ŜS\u{302}ŝs\u{302}ŞS\u{327}şs\u{327}ŠS\u{30C}šs\u{30C}ŢT\u{327}ţt\u{327}ŤT\u{30C}ťt\u{30C}ŨU\u{303}ũu\u{303}ŪU\u{304}ūu\u{304}ŬU\u{306}ŭu\u{306}ŮU\u{30A}ůu\u{30A}ŰU\u{30B}űu\u{30B}ŲU\u{328}ųu\u{328}ŴW\u{302}ŵw\u{302}ŶY\u{302}ŷy\u{302}ŸY\u{308}ŹZ\u{301}źz\u{301}ŻZ\u{307}żz\u{307}ŽZ\u{30C}žz\u{30C}ƠO\u{31B}ơo\u{31B}ƯU\u{31B}ưu\u{31B}ǍA\u{30C}ǎa\u{30C}ǏI\u{30C}ǐi\u{30C}ǑO\u{30C}ǒo\u{30C}ǓU\u{30C}ǔu\u{30C}ǕÜ\u{304}ǖü\u{304}ǗÜ\u{301}ǘü\u{301}ǙÜ\u{30C}ǚü\u{30C}ǛÜ\u{300}ǜü\u{300}ǞÄ\u{304}ǟä\u{304}ǠȦ\u{304}ǡȧ\u{304}ǢÆ\u{304}ǣæ\u{304}ǦG\u{30C}ǧg\u{30C}ǨK\u{30C}ǩk\u{30C}ǪO\u{328}ǫo\u{328}ǬǪ\u{304}ǭǫ\u{304}ǮƷ\u{30C}ǯʒ\u{30C}ǰj\u{30C}ǴG\u{301}ǵg\u{301}ǸN\u{300}ǹn\u{300}ǺÅ\u{301}ǻå\u{301}ǼÆ\u{301}ǽæ\u{301}ǾØ\u{301}ǿø\u{301}ȀA\u{30F}ȁa\u{30F}ȂA\u{311}ȃa\u{311}ȄE\u{30F}ȅe\u{30F}ȆE\u{311}ȇe\u{311}ȈI\u{30F}ȉi\u{30F}ȊI\u{311}ȋi\u{311}ȌO\u{30F}ȍo\u{30F}ȎO\u{311}ȏo\u{311}ȐR\u{30F}ȑr\u{30F}ȒR\u{311}ȓr\u{311}ȔU\u{30F}ȕu\u{30F}ȖU\u{311}ȗu\u{311}ȘS\u{326}șs\u{326}ȚT\u{326}țt\u{326}ȞH\u{30C}ȟh\u{30C}ȦA\u{307}ȧa\u{307}ȨE\u{327}ȩe\u{327}ȪÖ\u{304}ȫö\u{304}ȬÕ\u{304}ȭõ\u{304}ȮO\u{307}ȯo\u{307}ȰȮ\u{304}ȱȯ\u{304}ȲY\u{304}ȳy\u{304}΅¨\u{301}ΆΑ\u{301}ΈΕ\u{301}ΉΗ\u{301}ΊΙ\u{301}ΌΟ\u{301}ΎΥ\u{301}ΏΩ\u{301}ΐϊ\u{301}ΪΙ\u{308}ΫΥ\u{308}άα\u{301}έε\u{301}ήη\u{301}ίι\u{301}ΰϋ\u{301}ϊι\u{308}ϋυ\u{308}όο\u{301}ύυ\u{301}ώω\u{301}ϓϒ\u{301}ϔϒ\u{308}ЀЕ\u{300}ЁЕ\u{308}ЃГ\u{301}ЇІ\u{308}ЌК\u{301}ЍИ\u{300}ЎУ\u{306}ЙИ\u{306}йи\u{306}ѐе\u{300}ёе\u{308}ѓг\u{301}їі\u{308}ќк\u{301}ѝи\u{300}ўу\u{306}ѶѴ\u{30F}ѷѵ\u{30F}ӁЖ\u{306}ӂж\u{306}ӐА\u{306}ӑа\u{306}ӒА\u{308}ӓа\u{308}ӖЕ\u{306}ӗе\u{306}ӚӘ\u{308}ӛә\u{308}ӜЖ\u{308}ӝж\u{308}ӞЗ\u{308}ӟз\u{308}ӢИ\u{304}ӣи\u{304}ӤИ\u{308}ӥи\u{308}ӦО\u{308}ӧо\u{308}ӪӨ\u{308}ӫө\u{308}ӬЭ\u{308}ӭэ\u{308}ӮУ\u{304}ӯу\u{304}ӰУ\u{308}ӱу\u{308}ӲУ\u{30B}ӳу\u{30B}ӴЧ\u{308}ӵч\u{308}ӸЫ\u{308}ӹы\u{308}آا\u{653}أا\u{654}ؤو\u{654}إا\u{655}ئي\u{654}ۀە\u{654}ۂہ\u{654}ۓے\u{654}ऩन\u{93C}ऱर\u{93C}ऴळ\u{93C}োোৌৌୈୈୋୋୌୌஔஔொொோோௌௌైె\u{C56}ೀೀೇೇೈೈೊೊೋೋൊൊോോൌൌේෙ\u{DCA}ොොෝො\u{DCA}ෞෞဦဦᬆᬆᬈᬈᬊᬊᬌᬌᬎᬎᬒᬒᬻᬻᬽᬽᭀᭀᭁᭁᭃᭃḀA\u{325}ḁa\u{325}ḂB\u{307}ḃb\u{307}ḄB\u{323}ḅb\u{323}ḆB\u{331}ḇb\u{331}ḈÇ\u{301}ḉç\u{301}ḊD\u{307}ḋd\u{307}ḌD\u{323}ḍd\u{323}ḎD\u{331}ḏd\u{331}ḐD\u{327}ḑd\u{327}ḒD\u{32D}ḓd\u{32D}ḔĒ\u{300}ḕē\u{300}ḖĒ\u{301}ḗē\u{301}ḘE\u{32D}ḙe\u{32D}ḚE\u{330}ḛe\u{330}ḜȨ\u{306}ḝȩ\u{306}ḞF\u{307}ḟf\u{307}ḠG\u{304}ḡg\u{304}ḢH\u{307}ḣh\u{307}ḤH\u{323}ḥh\u{323}ḦH\u{308}ḧh\u{308}ḨH\u{327}ḩh\u{327}ḪH\u{32E}ḫh\u{32E}ḬI\u{330}ḭi\u{330}ḮÏ\u{301}ḯï\u{301}ḰK\u{301}ḱk\u{301}ḲK\u{323}ḳk\u{323}ḴK\u{331}ḵk\u{331}ḶL\u{323}ḷl\u{323}ḸḶ\u{304}ḹḷ\u{304}ḺL\u{331}ḻl\u{331}ḼL\u{32D}ḽl\u{32D}ḾM\u{301}ḿm\u{301}ṀM\u{307}ṁm\u{307}ṂM\u{323}ṃm\u{323}ṄN\u{307}ṅn\u{307}ṆN\u{323}ṇn\u{323}ṈN\u{331}ṉn\u{331}ṊN\u{32D}ṋn\u{32D}ṌÕ\u{301}ṍõ\u{301}ṎÕ\u{308}ṏõ\u{308}ṐŌ\u{300}ṑō\u{300}ṒŌ\u{301}ṓō\u{301}ṔP\u{301}ṕp\u{301}ṖP\u{307}ṗp\u{307}ṘR\u{307}ṙr\u{307}ṚR\u{323}ṛr\u{323}ṜṚ\u{304}ṝṛ\u{304}ṞR\u{331}ṟr\u{331}ṠS\u{307}ṡs\u{307}ṢS\u{323}ṣs\u{323}ṤŚ\u{307}ṥś\u{307}ṦŠ\u{307}ṧš\u{307}ṨṢ\u{307}ṩṣ\u{307}ṪT\u{307}ṫt\u{307}ṬT\u{323}ṭt\u{323}ṮT\u{331}ṯt\u{331}ṰT\u{32D}ṱt\u{32D}ṲU\u{324}ṳu\u{324}ṴU\u{330}ṵu\u{330}ṶU\u{32D}ṷu\u{32D}ṸŨ\u{301}ṹũ\u{301}ṺŪ\u{308}ṻū\u{308}ṼV\u{303}ṽv\u{303}ṾV\u{323}ṿv\u{323}ẀW\u{300}ẁw\u{300}ẂW\u{301}ẃw\u{301}ẄW\u{308}ẅw\u{308}ẆW\u{307}ẇw\u{307}ẈW\u{323}ẉw\u{323}ẊX\u{307}ẋx\u{307}ẌX\u{308}ẍx\u{308}ẎY\u{307}ẏy\u{307}ẐZ\u{302}ẑz\u{302}ẒZ\u{323}ẓz\u{323}ẔZ\u{331}ẕz\u{331}ẖh\u{331}ẗt\u{308}ẘw\u{30A}ẙy\u{30A}ẛſ\u{307}ẠA\u{323}ạa\u{323}ẢA\u{309}ảa\u{309}ẤÂ\u{301}ấâ\u{301}ẦÂ\u{300}ầâ\u{300}ẨÂ\u{309}ẩâ\u{309}ẪÂ\u{303}ẫâ\u{303}ẬẠ\u{302}ậạ\u{302}ẮĂ\u{301}ắă\u{301}ẰĂ\u{300}ằă\u{300}ẲĂ\u{309}ẳă\u{309}ẴĂ\u{303}ẵă\u{303}ẶẠ\u{306}ặạ\u{306}ẸE\u{323}ẹe\u{323}ẺE\u{309}ẻe\u{309}ẼE\u{303}ẽe\u{303}ẾÊ\u{301}ếê\u{301}ỀÊ\u{300}ềê\u{300}ỂÊ\u{309}ểê\u{309}ỄÊ\u{303}ễê\u{303}ỆẸ\u{302}ệẹ\u{302}ỈI\u{309}ỉi\u{309}ỊI\u{323}ịi\u{323}ỌO\u{323}ọo\u{323}ỎO\u{309}ỏo\u{309}ỐÔ\u{301}ốô\u{301}ỒÔ\u{300}ồô\u{300}ỔÔ\u{309}ổô\u{309}ỖÔ\u{303}ỗô\u{303}ỘỌ\u{302}ộọ\u{302}ỚƠ\u{301}ớơ\u{301}ỜƠ\u{300}ờơ\u{300}ỞƠ\u{309}ởơ\u{309}ỠƠ\u{303}ỡơ\u{303}ỢƠ\u{323}ợơ\u{323}ỤU\u{323}ụu\u{323}ỦU\u{309}ủu\u{309}ỨƯ\u{301}ứư\u{301}ỪƯ\u{300}ừư\u{300}ỬƯ\u{309}ửư\u{309}ỮƯ\u{303}ữư\u{303}ỰƯ\u{323}ựư\u{323}ỲY\u{300}ỳy\u{300}ỴY\u{323}ỵy\u{323}ỶY\u{309}ỷy\u{309}ỸY\u{303}ỹy\u{303}ἀα\u{313}ἁα\u{314}ἂἀ\u{300}ἃἁ\u{300}ἄἀ\u{301}ἅἁ\u{301}ἆἀ\u{342}ἇἁ\u{342}ἈΑ\u{313}ἉΑ\u{314}ἊἈ\u{300}ἋἉ\u{300}ἌἈ\u{301}ἍἉ\u{301}ἎἈ\u{342}ἏἉ\u{342}ἐε\u{313}ἑε\u{314}ἒἐ\u{300}ἓἑ\u{300}ἔἐ\u{301}ἕἑ\u{301}ἘΕ\u{313}ἙΕ\u{314}ἚἘ\u{300}ἛἙ\u{300}ἜἘ\u{301}ἝἙ\u{301}ἠη\u{313}ἡη\u{314}ἢἠ\u{300}ἣἡ\u{300}ἤἠ\u{301}ἥἡ\u{301}ἦἠ\u{342}ἧἡ\u{342}ἨΗ\u{313}ἩΗ\u{314}ἪἨ\u{300}ἫἩ\u{300}ἬἨ\u{301}ἭἩ\u{301}ἮἨ\u{342}ἯἩ\u{342}ἰι\u{313}ἱι\u{314}ἲἰ\u{300}ἳἱ\u{300}ἴἰ\u{301}ἵἱ\u{301}ἶἰ\u{342}ἷἱ\u{342}ἸΙ\u{313}ἹΙ\u{314}ἺἸ\u{300}ἻἹ\u{300}ἼἸ\u{301}ἽἹ\u{301}ἾἸ\u{342}ἿἹ\u{342}ὀο\u{313}ὁο\u{314}ὂὀ\u{300}ὃὁ\u{300}ὄὀ\u{301}ὅὁ\u{301}ὈΟ\u{313}ὉΟ\u{314}ὊὈ\u{300}ὋὉ\u{300}ὌὈ\u{301}ὍὉ\u{301}ὐυ\u{313}ὑυ\u{314}ὒὐ\u{300}ὓὑ\u{300}ὔὐ\u{301}ὕὑ\u{301}ὖὐ\u{342}ὗὑ\u{342}ὙΥ\u{314}ὛὙ\u{300}ὝὙ\u{301}ὟὙ\u{342}ὠω\u{313}ὡω\u{314}ὢὠ\u{300}ὣὡ\u{300}ὤὠ\u{301}ὥὡ\u{301}ὦὠ\u{342}ὧὡ\u{342}ὨΩ\u{313}ὩΩ\u{314}ὪὨ\u{300}ὫὩ\u{300}ὬὨ\u{301}ὭὩ\u{301}ὮὨ\u{342}ὯὩ\u{342}ὰα\u{300}ὲε\u{300}ὴη\u{300}ὶι\u{300}ὸο\u{300}ὺυ\u{300}ὼω\u{300}ᾀἀ\u{345}ᾁἁ\u{345}ᾂἂ\u{345}ᾃἃ\u{345}ᾄἄ\u{345}ᾅἅ\u{345}ᾆἆ\u{345}ᾇἇ\u{345}ᾈἈ\u{345}ᾉἉ\u{345}ᾊἊ\u{345}ᾋἋ\u{345}ᾌἌ\u{345}ᾍἍ\u{345}ᾎἎ\u{345}ᾏἏ\u{345}ᾐἠ\u{345}ᾑἡ\u{345}ᾒἢ\u{345}ᾓἣ\u{345}ᾔἤ\u{345}ᾕἥ\u{345}ᾖἦ\u{345}ᾗἧ\u{345}ᾘἨ\u{345}ᾙἩ\u{345}ᾚἪ\u{345}ᾛἫ\u{345}ᾜἬ\u{345}ᾝἭ\u{345}ᾞἮ\u{345}ᾟἯ\u{345}ᾠὠ\u{345}ᾡὡ\u{345}ᾢὢ\u{345}ᾣὣ\u{345}ᾤὤ\u{345}ᾥὥ\u{345}ᾦὦ\u{345}ᾧὧ\u{345}ᾨὨ\u{345}ᾩὩ\u{345}ᾪὪ\u{345}ᾫὫ\u{345}ᾬὬ\u{345}ᾭὭ\u{345}ᾮὮ\u{345}ᾯὯ\u{345}ᾰα\u{306}ᾱα\u{304}ᾲὰ\u{345}ᾳα\u{345}ᾴά\u{345}ᾶα\u{342}ᾷᾶ\u{345}ᾸΑ\u{306}ᾹΑ\u{304}ᾺΑ\u{300}ᾼΑ\u{345}῁¨\u{342}ῂὴ\u{345}ῃη\u{345}ῄή\u{345}ῆη\u{342}ῇῆ\u{345}ῈΕ\u{300}ῊΗ\u{300}ῌΗ\u{345}῍᾿\u{300}῎᾿\u{301}῏᾿\u{342}ῐι\u{306}ῑι\u{304}ῒϊ\u{300}ῖι\u{342}ῗϊ\u{342}ῘΙ\u{306}ῙΙ\u{304}ῚΙ\u{300}῝῾\u{300}῞῾\u{301}῟῾\u{342}ῠυ\u{306}ῡυ\u{304}ῢϋ\u{300}ῤρ\u{313}ῥρ\u{314}ῦυ\u{342}ῧϋ\u{342}ῨΥ\u{306}ῩΥ\u{304}ῪΥ\u{300}ῬΡ\u{314}῭¨\u{300}ῲὼ\u{345}ῳω\u{345}ῴώ\u{345}ῶω\u{342}ῷῶ\u{345}ῸΟ\u{300}ῺΩ\u{300}ῼΩ\u{345}↚←\u{338}↛→\u{338}↮↔\u{338}⇍⇐\u{338}⇎⇔\u{338}⇏⇒\u{338}∄∃\u{338}∉∈\u{338}∌∋\u{338}∤∣\u{338}∦∥\u{338}≁∼\u{338}≄≃\u{338}≇≅\u{338}≉≈\u{338}≠=\u{338}≢≡\u{338}≭≍\u{338}≮<\u{338}≯>\u{338}≰≤\u{338}≱≥\u{338}≴≲\u{338}≵≳\u{338}≸≶\u{338}≹≷\u{338}⊀≺\u{338}⊁≻\u{338}⊄⊂\u{338}⊅⊃\u{338}⊈⊆\u{338}⊉⊇\u{338}⊬⊢\u{338}⊭⊨\u{338}⊮⊩\u{338}⊯⊫\u{338}⋠≼\u{338}⋡≽\u{338}⋢⊑\u{338}⋣⊒\u{338}⋪⊲\u{338}⋫⊳\u{338}⋬⊴\u{338}⋭⊵\u{338}がか\u{3099}ぎき\u{3099}ぐく\u{3099}げけ\u{3099}ごこ\u{3099}ざさ\u{3099}じし\u{3099}ずす\u{3099}ぜせ\u{3099}ぞそ\u{3099}だた\u{3099}ぢち\u{3099}づつ\u{3099}でて\u{3099}どと\u{3099}ばは\u{3099}ぱは\u{309A}びひ\u{3099}ぴひ\u{309A}ぶふ\u{3099}ぷふ\u{309A}べへ\u{3099}ぺへ\u{309A}ぼほ\u{3099}ぽほ\u{309A}ゔう\u{3099}ゞゝ\u{3099}ガカ\u{3099}ギキ\u{3099}グク\u{3099}ゲケ\u{3099}ゴコ\u{3099}ザサ\u{3099}ジシ\u{3099}ズス\u{3099}ゼセ\u{3099}ゾソ\u{3099}ダタ\u{3099}ヂチ\u{3099}ヅツ\u{3099}デテ\u{3099}ドト\u{3099}バハ\u{3099}パハ\u{309A}ビヒ\u{3099}ピヒ\u{309A}ブフ\u{3099}プフ\u{309A}ベヘ\u{3099}ペヘ\u{309A}ボホ\u{3099}ポホ\u{309A}ヴウ\u{3099}ヷワ\u{3099}ヸヰ\u{3099}ヹヱ\u{3099}ヺヲ\u{3099}ヾヽ\u{3099}";
/// A character that is another one (the Angstrom sign).
const ONE: &str = "\u{340}\u{300}\u{341}\u{301}\u{343}\u{313}ʹʹ;;··άάέέήήίίόόύύώώΆΆιιΈΈΉΉΐΐΊΊΰΰΎΎ΅΅``ΌΌΏΏ´´\u{2000}\u{2002}\u{2001}\u{2003}ΩΩKKÅÅ〈〈〉〉";
/// As TWO, for those that composing doesn't bring back.
const ODD: &str = "\u{344}\u{308}\u{301}क़क\u{93C}ख़ख\u{93C}ग़ग\u{93C}ज़ज\u{93C}ड़ड\u{93C}ढ़ढ\u{93C}फ़फ\u{93C}य़य\u{93C}ড়ড\u{9BC}ঢ়ঢ\u{9BC}য়য\u{9BC}ਲ਼ਲ\u{A3C}ਸ਼ਸ\u{A3C}ਖ਼ਖ\u{A3C}ਗ਼ਗ\u{A3C}ਜ਼ਜ\u{A3C}ਫ਼ਫ\u{A3C}ଡ଼ଡ\u{B3C}ଢ଼ଢ\u{B3C}གྷགྷཌྷཌྷདྷདྷབྷབྷཛྷཛྷཀྵཀྵཱི\u{F71}\u{F72}ཱུ\u{F71}\u{F74}ྲྀྲ\u{F80}ླྀླ\u{F80}ཱྀ\u{F71}\u{F80}ྒྷྒྷྜྷྜྷྡྷྡྷྦྷྦྷྫྷྫྷྐྵྐྵ⫝̸⫝\u{338}יִי\u{5B4}ײַײ\u{5B7}שׁש\u{5C1}שׂש\u{5C2}שּׁשּ\u{5C1}שּׂשּ\u{5C2}אַא\u{5B7}אָא\u{5B8}אּא\u{5BC}בּב\u{5BC}גּג\u{5BC}דּד\u{5BC}הּה\u{5BC}וּו\u{5BC}זּז\u{5BC}טּט\u{5BC}יּי\u{5BC}ךּך\u{5BC}כּכ\u{5BC}לּל\u{5BC}מּמ\u{5BC}נּנ\u{5BC}סּס\u{5BC}ףּף\u{5BC}פּפ\u{5BC}צּצ\u{5BC}קּק\u{5BC}רּר\u{5BC}שּש\u{5BC}תּת\u{5BC}וֹו\u{5B9}בֿב\u{5BF}כֿכ\u{5BF}פֿפ\u{5BF}";
/// The compatibility forms (`ﬁ`, `²`): how many characters (`a` is 1), the
/// character, and those it stands for.
const COMPAT: &str = "a\u{A0}\u{20}b¨\u{20}\u{308}aªab¯\u{20}\u{304}a²2a³3b´\u{20}\u{301}aµμb¸\u{20}\u{327}a¹1aºoc¼1⁄4c½1⁄2c¾3⁄4bĲIJbĳijbĿL·bŀl·bŉʼnaſscǄDZ\u{30C}cǅDz\u{30C}cǆdz\u{30C}bǇLJbǈLjbǉljbǊNJbǋNjbǌnjbǱDZbǲDzbǳdzaʰhaʱɦaʲjaʳraʴɹaʵɻaʶʁaʷwaʸyb˘\u{20}\u{306}b˙\u{20}\u{307}b˚\u{20}\u{30A}b˛\u{20}\u{328}b˜\u{20}\u{303}b˝\u{20}\u{30B}aˠɣaˡlaˢsaˣxaˤʕbͺ\u{20}\u{345}b΄\u{20}\u{301}aϐβaϑθaϒΥaϕφaϖπaϰκaϱρaϲςaϴΘaϵεaϹΣbևեւbٵاٴbٶوٴbٷۇٴbٸيٴbำําbຳໍາbໜຫນbໝຫມa༌་cཷྲ\u{F71}\u{F80}cཹླ\u{F71}\u{F80}aჼნaᴬAaᴭÆaᴮBaᴰDaᴱEaᴲƎaᴳGaᴴHaᴵIaᴶJaᴷKaᴸLaᴹMaᴺNaᴼOaᴽȢaᴾPaᴿRaᵀTaᵁUaᵂWaᵃaaᵄɐaᵅɑaᵆᴂaᵇbaᵈdaᵉeaᵊəaᵋɛaᵌɜaᵍgaᵏkaᵐmaᵑŋaᵒoaᵓɔaᵔᴖaᵕᴗaᵖpaᵗtaᵘuaᵙᴝaᵚɯaᵛvaᵜᴥaᵝβaᵞγaᵟδaᵠφaᵡχaᵢiaᵣraᵤuaᵥvaᵦβaᵧγaᵨρaᵩφaᵪχaᵸнaᶛɒaᶜcaᶝɕaᶞðaᶟɜaᶠfaᶡɟaᶢɡaᶣɥaᶤɨaᶥɩaᶦɪaᶧᵻaᶨʝaᶩɭaᶪᶅaᶫʟaᶬɱaᶭɰaᶮɲaᶯɳaᶰɴaᶱɵaᶲɸaᶳʂaᶴʃaᶵƫaᶶʉaᶷʊaᶸᴜaᶹʋaᶺʌaᶻzaᶼʐaᶽʑaᶾʒaᶿθbẚaʾb᾽\u{20}\u{313}b᾿\u{20}\u{313}b῀\u{20}\u{342}b῾\u{20}\u{314}a\u{2002}\u{20}a\u{2003}\u{20}a\u{2004}\u{20}a\u{2005}\u{20}a\u{2006}\u{20}a\u{2007}\u{20}a\u{2008}\u{20}a\u{2009}\u{20}a\u{200A}\u{20}a‑‐b‗\u{20}\u{333}a․.b‥..c…...a\u{202F}\u{20}b″′′c‴′′′b‶‵‵c‷‵‵‵b‼!!b‾\u{20}\u{305}b⁇??b⁈?!b⁉!?d⁗′′′′a\u{205F}\u{20}a⁰0aⁱia⁴4a⁵5a⁶6a⁷7a⁸8a⁹9a⁺+a⁻−a⁼=a⁽(a⁾)aⁿna₀0a₁1a₂2a₃3a₄4a₅5a₆6a₇7a₈8a₉9a₊+a₋−a₌=a₍(a₎)aₐaaₑeaₒoaₓxaₔəaₕhaₖkaₗlaₘmaₙnaₚpaₛsaₜtb₨Rsc℀a/cc℁a/saℂCb℃°Cc℅c/oc℆c/uaℇƐb℉°FaℊgaℋHaℌHaℍHaℎhaℏħaℐIaℑIaℒLaℓlaℕNb№NoaℙPaℚQaℛRaℜRaℝRb℠SMc℡TELb™TMaℤZaℨZaℬBaℭCaℯeaℰEaℱFaℳMaℴoaℵאaℶבaℷגaℸדaℹic℻FAXaℼπaℽγaℾΓaℿΠa⅀∑aⅅDaⅆdaⅇeaⅈiaⅉjc⅐1⁄7c⅑1⁄9d⅒1⁄10c⅓1⁄3c⅔2⁄3c⅕1⁄5c⅖2⁄5c⅗3⁄5c⅘4⁄5c⅙1⁄6c⅚5⁄6c⅛1⁄8c⅜3⁄8c⅝5⁄8c⅞7⁄8b⅟1⁄aⅠIbⅡIIcⅢIIIbⅣIVaⅤVbⅥVIcⅦVIIdⅧVIIIbⅨIXaⅩXbⅪXIcⅫXIIaⅬLaⅭCaⅮDaⅯMaⅰibⅱiicⅲiiibⅳivaⅴvbⅵvicⅶviidⅷviiibⅸixaⅹxbⅺxicⅻxiiaⅼlaⅽcaⅾdaⅿmc↉0⁄3b∬∫∫c∭∫∫∫b∯∮∮c∰∮∮∮a①1a②2a③3a④4a⑤5a⑥6a⑦7a⑧8a⑨9b⑩10b⑪11b⑫12b⑬13b⑭14b⑮15b⑯16b⑰17b⑱18b⑲19b⑳20c⑴(1)c⑵(2)c⑶(3)c⑷(4)c⑸(5)c⑹(6)c⑺(7)c⑻(8)c⑼(9)d⑽(10)d⑾(11)d⑿(12)d⒀(13)d⒁(14)d⒂(15)d⒃(16)d⒄(17)d⒅(18)d⒆(19)d⒇(20)b⒈1.b⒉2.b⒊3.b⒋4.b⒌5.b⒍6.b⒎7.b⒏8.b⒐9.c⒑10.c⒒11.c⒓12.c⒔13.c⒕14.c⒖15.c⒗16.c⒘17.c⒙18.c⒚19.c⒛20.c⒜(a)c⒝(b)c⒞(c)c⒟(d)c⒠(e)c⒡(f)c⒢(g)c⒣(h)c⒤(i)c⒥(j)c⒦(k)c⒧(l)c⒨(m)c⒩(n)c⒪(o)c⒫(p)c⒬(q)c⒭(r)c⒮(s)c⒯(t)c⒰(u)c⒱(v)c⒲(w)c⒳(x)c⒴(y)c⒵(z)aⒶAaⒷBaⒸCaⒹDaⒺEaⒻFaⒼGaⒽHaⒾIaⒿJaⓀKaⓁLaⓂMaⓃNaⓄOaⓅPaⓆQaⓇRaⓈSaⓉTaⓊUaⓋVaⓌWaⓍXaⓎYaⓏZaⓐaaⓑbaⓒcaⓓdaⓔeaⓕfaⓖgaⓗhaⓘiaⓙjaⓚkaⓛlaⓜmaⓝnaⓞoaⓟpaⓠqaⓡraⓢsaⓣtaⓤuaⓥvaⓦwaⓧxaⓨyaⓩza⓪0d⨌∫∫∫∫c⩴::=b⩵==c⩶===aⱼjaⱽVaⵯⵡa⺟母a⻳龟a⼀一a⼁丨a⼂丶a⼃丿a⼄乙a⼅亅a⼆二a⼇亠a⼈人a⼉儿a⼊入a⼋八a⼌冂a⼍冖a⼎冫a⼏几a⼐凵a⼑刀a⼒力a⼓勹a⼔匕a⼕匚a⼖匸a⼗十a⼘卜a⼙卩a⼚厂a⼛厶a⼜又a⼝口a⼞囗a⼟土a⼠士a⼡夂a⼢夊a⼣夕a⼤大a⼥女a⼦子a⼧宀a⼨寸a⼩小a⼪尢a⼫尸a⼬屮a⼭山a⼮巛a⼯工a⼰己a⼱巾a⼲干a⼳幺a⼴广a⼵廴a⼶廾a⼷弋a⼸弓a⼹彐a⼺彡a⼻彳a⼼心a⼽戈a⼾戶a⼿手a⽀支a⽁攴a⽂文a⽃斗a⽄斤a⽅方a⽆无a⽇日a⽈曰a⽉月a⽊木a⽋欠a⽌止a⽍歹a⽎殳a⽏毋a⽐比a⽑毛a⽒氏a⽓气a⽔水a⽕火a⽖爪a⽗父a⽘爻a⽙爿a⽚片a⽛牙a⽜牛a⽝犬a⽞玄a⽟玉a⽠瓜a⽡瓦a⽢甘a⽣生a⽤用a⽥田a⽦疋a⽧疒a⽨癶a⽩白a⽪皮a⽫皿a⽬目a⽭矛a⽮矢a⽯石a⽰示a⽱禸a⽲禾a⽳穴a⽴立a⽵竹a⽶米a⽷糸a⽸缶a⽹网a⽺羊a⽻羽a⽼老a⽽而a⽾耒a⽿耳a⾀聿a⾁肉a⾂臣a⾃自a⾄至a⾅臼a⾆舌a⾇舛a⾈舟a⾉艮a⾊色a⾋艸a⾌虍a⾍虫a⾎血a⾏行a⾐衣a⾑襾a⾒見a⾓角a⾔言a⾕谷a⾖豆a⾗豕a⾘豸a⾙貝a⾚赤a⾛走a⾜足a⾝身a⾞車a⾟辛a⾠辰a⾡辵a⾢邑a⾣酉a⾤釆a⾥里a⾦金a⾧長a⾨門a⾩阜a⾪隶a⾫隹a⾬雨a⾭靑a⾮非a⾯面a⾰革a⾱韋a⾲韭a⾳音a⾴頁a⾵風a⾶飛a⾷食a⾸首a⾹香a⾺馬a⾻骨a⾼高a⾽髟a⾾鬥a⾿鬯a⿀鬲a⿁鬼a⿂魚a⿃鳥a⿄鹵a⿅鹿a⿆麥a⿇麻a⿈黃a⿉黍a⿊黑a⿋黹a⿌黽a⿍鼎a⿎鼓a⿏鼠a⿐鼻a⿑齊a⿒齒a⿓龍a⿔龜a⿕龠a\u{3000}\u{20}a〶〒a〸十a〹卄a〺卅b゛\u{20}\u{3099}b゜\u{20}\u{309A}bゟよりbヿコトa㆒一a㆓二a㆔三a㆕四a㆖上a㆗中a㆘下a㆙甲a㆚乙a㆛丙a㆜丁a㆝天a㆞地a㆟人c㈀(ᄀ)c㈁(ᄂ)c㈂(ᄃ)c㈃(ᄅ)c㈄(ᄆ)c㈅(ᄇ)c㈆(ᄉ)c㈇(ᄋ)c㈈(ᄌ)c㈉(ᄎ)c㈊(ᄏ)c㈋(ᄐ)c㈌(ᄑ)c㈍(ᄒ)d㈎(가)d㈏(나)d㈐(다)d㈑(라)d㈒(마)d㈓(바)d㈔(사)d㈕(아)d㈖(자)d㈗(차)d㈘(카)d㈙(타)d㈚(파)d㈛(하)d㈜(주)g㈝(오전)f㈞(오후)c㈠(一)c㈡(二)c㈢(三)c㈣(四)c㈤(五)c㈥(六)c㈦(七)c㈧(八)c㈨(九)c㈩(十)c㈪(月)c㈫(火)c㈬(水)c㈭(木)c㈮(金)c㈯(土)c㈰(日)c㈱(株)c㈲(有)c㈳(社)c㈴(名)c㈵(特)c㈶(財)c㈷(祝)c㈸(労)c㈹(代)c㈺(呼)c㈻(学)c㈼(監)c㈽(企)c㈾(資)c㈿(協)c㉀(祭)c㉁(休)c㉂(自)c㉃(至)a㉄問a㉅幼a㉆文a㉇箏c㉐PTEb㉑21b㉒22b㉓23b㉔24b㉕25b㉖26b㉗27b㉘28b㉙29b㉚30b㉛31b㉜32b㉝33b㉞34b㉟35a㉠ᄀa㉡ᄂa㉢ᄃa㉣ᄅa㉤ᄆa㉥ᄇa㉦ᄉa㉧ᄋa㉨ᄌa㉩ᄎa㉪ᄏa㉫ᄐa㉬ᄑa㉭ᄒb㉮가b㉯나b㉰다b㉱라b㉲마b㉳바b㉴사b㉵아b㉶자b㉷차b㉸카b㉹타b㉺파b㉻하e㉼참고d㉽주의b㉾우a㊀一a㊁二a㊂三a㊃四a㊄五a㊅六a㊆七a㊇八a㊈九a㊉十a㊊月a㊋火a㊌水a㊍木a㊎金a㊏土a㊐日a㊑株a㊒有a㊓社a㊔名a㊕特a㊖財a㊗祝a㊘労a㊙秘a㊚男a㊛女a㊜適a㊝優a㊞印a㊟注a㊠項a㊡休a㊢写a㊣正a㊤上a㊥中a㊦下a㊧左a㊨右a㊩医a㊪宗a㊫学a㊬監a㊭企a㊮資a㊯協a㊰夜b㊱36b㊲37b㊳38b㊴39b㊵40b㊶41b㊷42b㊸43b㊹44b㊺45b㊻46b㊼47b㊽48b㊾49b㊿50b㋀1月b㋁2月b㋂3月b㋃4月b㋄5月b㋅6月b㋆7月b㋇8月b㋈9月c㋉10月c㋊11月c㋋12月b㋌Hgc㋍ergb㋎eVc㋏LTDa㋐アa㋑イa㋒ウa㋓エa㋔オa㋕カa㋖キa㋗クa㋘ケa㋙コa㋚サa㋛シa㋜スa㋝セa㋞ソa㋟タa㋠チa㋡ツa㋢テa㋣トa㋤ナa㋥ニa㋦ヌa㋧ネa㋨ノa㋩ハa㋪ヒa㋫フa㋬ヘa㋭ホa㋮マa㋯ミa㋰ムa㋱メa㋲モa㋳ヤa㋴ユa㋵ヨa㋶ラa㋷リa㋸ルa㋹レa㋺ロa㋻ワa㋼ヰa㋽ヱa㋾ヲb㋿令和e㌀アハ\u{309A}ートd㌁アルファe㌂アンヘ\u{309A}アc㌃アールe㌄イニンク\u{3099}c㌅インチc㌆ウォンf㌇エスクート\u{3099}d㌈エーカーc㌉オンスc㌊オームc㌋カイリd㌌カラットd㌍カロリーd㌎カ\u{3099}ロンd㌏カ\u{3099}ンマd㌐キ\u{3099}カ\u{3099}d㌑キ\u{3099}ニーd㌒キュリーf㌓キ\u{3099}ルタ\u{3099}ーb㌔キロf㌕キロク\u{3099}ラムf㌖キロメートルe㌗キロワットd㌘ク\u{3099}ラムf㌙ク\u{3099}ラムトンf㌚クルセ\u{3099}イロd㌛クローネc㌜ケースc㌝コルナd㌞コーホ\u{309A}d㌟サイクルe㌠サンチームe㌡シリンク\u{3099}c㌢センチc㌣セントd㌤タ\u{3099}ースc㌥テ\u{3099}シc㌦ト\u{3099}ルb㌧トンb㌨ナノc㌩ノットc㌪ハイツf㌫ハ\u{309A}ーセントd㌬ハ\u{309A}ーツe㌭ハ\u{3099}ーレルf㌮ヒ\u{309A}アストルd㌯ヒ\u{309A}クルc㌰ヒ\u{309A}コc㌱ヒ\u{3099}ルf㌲ファラット\u{3099}d㌳フィートf㌴フ\u{3099}ッシェルc㌵フランe㌶ヘクタールc㌷ヘ\u{309A}ソd㌸ヘ\u{309A}ニヒc㌹ヘルツd㌺ヘ\u{309A}ンスe㌻ヘ\u{309A}ーシ\u{3099}d㌼ヘ\u{3099}ータe㌽ホ\u{309A}イントd㌾ホ\u{3099}ルトb㌿ホンe㍀ホ\u{309A}ント\u{3099}c㍁ホールc㍂ホーンd㍃マイクロc㍄マイルc㍅マッハc㍆マルクe㍇マンションd㍈ミクロンb㍉ミリf㍊ミリハ\u{3099}ールc㍋メカ\u{3099}e㍌メカ\u{3099}トンd㍍メートルd㍎ヤート\u{3099}c㍏ヤールc㍐ユアンd㍑リットルb㍒リラd㍓ルヒ\u{309A}ーe㍔ルーフ\u{3099}ルb㍕レムf㍖レントケ\u{3099}ンc㍗ワットb㍘0点b㍙1点b㍚2点b㍛3点b㍜4点b㍝5点b㍞6点b㍟7点b㍠8点b㍡9点c㍢10点c㍣11点c㍤12点c㍥13点c㍦14点c㍧15点c㍨16点c㍩17点c㍪18点c㍫19点c㍬20点c㍭21点c㍮22点c㍯23点c㍰24点c㍱hPab㍲dab㍳AUc㍴barb㍵oVb㍶pcb㍷dmc㍸dm2c㍹dm3b㍺IUb㍻平成b㍼昭和b㍽大正b㍾明治d㍿株式会社b㎀pAb㎁nAb㎂μAb㎃mAb㎄kAb㎅KBb㎆MBb㎇GBc㎈cald㎉kcalb㎊pFb㎋nFb㎌μFb㎍μgb㎎mgb㎏kgb㎐Hzc㎑kHzc㎒MHzc㎓GHzc㎔THzb㎕μlb㎖mlb㎗dlb㎘klb㎙fmb㎚nmb㎛μmb㎜mmb㎝cmb㎞kmc㎟mm2c㎠cm2b㎡m2c㎢km2c㎣mm3c㎤cm3b㎥m3c㎦km3c㎧m∕sd㎨m∕s2b㎩Pac㎪kPac㎫MPac㎬GPac㎭rade㎮rad∕sf㎯rad∕s2b㎰psb㎱nsb㎲μsb㎳msb㎴pVb㎵nVb㎶μVb㎷mVb㎸kVb㎹MVb㎺pWb㎻nWb㎼μWb㎽mWb㎾kWb㎿MWb㏀kΩb㏁MΩd㏂a.m.b㏃Bqb㏄ccb㏅cdd㏆C∕kgc㏇Co.b㏈dBb㏉Gyb㏊hab㏋HPb㏌inb㏍KKb㏎KMb㏏ktb㏐lmb㏑lnc㏒logb㏓lxb㏔mbc㏕milc㏖molb㏗PHd㏘p.m.c㏙PPMb㏚PRb㏛srb㏜Svb㏝Wbc㏞V∕mc㏟A∕mb㏠1日b㏡2日b㏢3日b㏣4日b㏤5日b㏥6日b㏦7日b㏧8日b㏨9日c㏩10日c㏪11日c㏫12日c㏬13日c㏭14日c㏮15日c㏯16日c㏰17日c㏱18日c㏲19日c㏳20日c㏴21日c㏵22日c㏶23日c㏷24日c㏸25日c㏹26日c㏺27日c㏻28日c㏼29日c㏽30日c㏾31日c㏿galbﬀffbﬁfibﬂflcﬃfficﬄfflbﬅstbﬆsta｟⦅a｠⦆a｡。a｢「a｣」a､、a･・aｦヲaｧァaｨィaｩゥaｪェaｫォaｬャaｭュaｮョaｯッaｰーaｱアaｲイaｳウaｴエaｵオaｶカaｷキaｸクaｹケaｺコaｻサaｼシaｽスaｾセaｿソaﾀタaﾁチaﾂツaﾃテaﾄトaﾅナaﾆニaﾇヌaﾈネaﾉノaﾊハaﾋヒaﾌフaﾍヘaﾎホaﾏマaﾐミaﾑムaﾒメaﾓモaﾔヤaﾕユaﾖヨaﾗラaﾘリaﾙルaﾚレaﾛロaﾜワaﾝンaﾞ\u{3099}aﾟ\u{309A}aﾠᅠaﾡᄀaﾢᄁaﾣᆪaﾤᄂaﾥᆬaﾦᆭaﾧᄃaﾨᄄaﾩᄅaﾪᆰaﾫᆱaﾬᆲaﾭᆳaﾮᆴaﾯᆵaﾰᄚaﾱᄆaﾲᄇaﾳᄈaﾴᄡaﾵᄉaﾶᄊaﾷᄋaﾸᄌaﾹᄍaﾺᄎaﾻᄏaﾼᄐaﾽᄑaﾾᄒaￂᅡaￃᅢaￄᅣaￅᅤaￆᅥaￇᅦaￊᅧaￋᅨaￌᅩaￍᅪaￎᅫaￏᅬaￒᅭaￓᅮaￔᅯaￕᅰaￖᅱaￗᅲaￚᅳaￛᅴaￜᅵa￠¢a￡£a￢¬b￣\u{20}\u{304}a￤¦a￥¥a￦₩a￨│a￩←a￪↑a￫→a￬↓a￭■a￮○";
/// The marks' combining classes, which their order goes by: first-last:class.
const CLASSES: &str = "300-314:230 315-315:232 316-319:220 31a-31a:232 31b-31b:216 31c-320:220 321-322:202 323-326:220 327-328:202 329-333:220 334-338:1 339-33c:220 33d-344:230 345-345:240 346-346:230 347-349:220 34a-34c:230 34d-34e:220 350-352:230 353-356:220 357-357:230 358-358:232 359-35a:220 35b-35b:230 35c-35c:233 35d-35e:234 35f-35f:233 360-361:234 362-362:233 363-36f:230 483-487:230 591-591:220 592-595:230 596-596:220 597-599:230 59a-59a:222 59b-59b:220 59c-5a1:230 5a2-5a7:220 5a8-5a9:230 5aa-5aa:220 5ab-5ac:230 5ad-5ad:222 5ae-5ae:228 5af-5af:230 5b0-5b0:10 5b1-5b1:11 5b2-5b2:12 5b3-5b3:13 5b4-5b4:14 5b5-5b5:15 5b6-5b6:16 5b7-5b7:17 5b8-5b8:18 5b9-5ba:19 5bb-5bb:20 5bc-5bc:21 5bd-5bd:22 5bf-5bf:23 5c1-5c1:24 5c2-5c2:25 5c4-5c4:230 5c5-5c5:220 5c7-5c7:18 610-617:230 618-618:30 619-619:31 61a-61a:32 64b-64b:27 64c-64c:28 64d-64d:29 64e-64e:30 64f-64f:31 650-650:32 651-651:33 652-652:34 653-654:230 655-656:220 657-65b:230 65c-65c:220 65d-65e:230 65f-65f:220 670-670:35 6d6-6dc:230 6df-6e2:230 6e3-6e3:220 6e4-6e4:230 6e7-6e8:230 6ea-6ea:220 6eb-6ec:230 6ed-6ed:220 711-711:36 730-730:230 731-731:220 732-733:230 734-734:220 735-736:230 737-739:220 73a-73a:230 73b-73c:220 73d-73d:230 73e-73e:220 73f-741:230 742-742:220 743-743:230 744-744:220 745-745:230 746-746:220 747-747:230 748-748:220 749-74a:230 7eb-7f1:230 7f2-7f2:220 7f3-7f3:230 7fd-7fd:220 816-819:230 81b-823:230 825-827:230 829-82d:230 859-85b:220 897-898:230 899-89b:220 89c-89f:230 8ca-8ce:230 8cf-8d3:220 8d4-8e1:230 8e3-8e3:220 8e4-8e5:230 8e6-8e6:220 8e7-8e8:230 8e9-8e9:220 8ea-8ec:230 8ed-8ef:220 8f0-8f0:27 8f1-8f1:28 8f2-8f2:29 8f3-8f5:230 8f6-8f6:220 8f7-8f8:230 8f9-8fa:220 8fb-8ff:230 93c-93c:7 94d-94d:9 951-951:230 952-952:220 953-954:230 9bc-9bc:7 9cd-9cd:9 9fe-9fe:230 a3c-a3c:7 a4d-a4d:9 abc-abc:7 acd-acd:9 b3c-b3c:7 b4d-b4d:9 bcd-bcd:9 c3c-c3c:7 c4d-c4d:9 c55-c55:84 c56-c56:91 cbc-cbc:7 ccd-ccd:9 d3b-d3c:9 d4d-d4d:9 dca-dca:9 e38-e39:103 e3a-e3a:9 e48-e4b:107 eb8-eb9:118 eba-eba:9 ec8-ecb:122 f18-f19:220 f35-f35:220 f37-f37:220 f39-f39:216 f71-f71:129 f72-f72:130 f74-f74:132 f7a-f7d:130 f80-f80:130 f82-f83:230 f84-f84:9 f86-f87:230 fc6-fc6:220 1037-1037:7 1039-103a:9 108d-108d:220 135d-135f:230 1714-1715:9 1734-1734:9 17d2-17d2:9 17dd-17dd:230 18a9-18a9:228 1939-1939:222 193a-193a:230 193b-193b:220 1a17-1a17:230 1a18-1a18:220 1a60-1a60:9 1a75-1a7c:230 1a7f-1a7f:220 1ab0-1ab4:230 1ab5-1aba:220 1abb-1abc:230 1abd-1abd:220 1abf-1ac0:220 1ac1-1ac2:230 1ac3-1ac4:220 1ac5-1ac9:230 1aca-1aca:220 1acb-1ace:230 1b34-1b34:7 1b44-1b44:9 1b6b-1b6b:230 1b6c-1b6c:220 1b6d-1b73:230 1baa-1bab:9 1be6-1be6:7 1bf2-1bf3:9 1c37-1c37:7 1cd0-1cd2:230 1cd4-1cd4:1 1cd5-1cd9:220 1cda-1cdb:230 1cdc-1cdf:220 1ce0-1ce0:230 1ce2-1ce8:1 1ced-1ced:220 1cf4-1cf4:230 1cf8-1cf9:230 1dc0-1dc1:230 1dc2-1dc2:220 1dc3-1dc9:230 1dca-1dca:220 1dcb-1dcc:230 1dcd-1dcd:234 1dce-1dce:214 1dcf-1dcf:220 1dd0-1dd0:202 1dd1-1df5:230 1df6-1df6:232 1df7-1df8:228 1df9-1df9:220 1dfa-1dfa:218 1dfb-1dfb:230 1dfc-1dfc:233 1dfd-1dfd:220 1dfe-1dfe:230 1dff-1dff:220 20d0-20d1:230 20d2-20d3:1 20d4-20d7:230 20d8-20da:1 20db-20dc:230 20e1-20e1:230 20e5-20e6:1 20e7-20e7:230 20e8-20e8:220 20e9-20e9:230 20ea-20eb:1 20ec-20ef:220 20f0-20f0:230 2cef-2cf1:230 2d7f-2d7f:9 2de0-2dff:230 302a-302a:218 302b-302b:228 302c-302c:232 302d-302d:222 302e-302f:224 3099-309a:8 a66f-a66f:230 a674-a67d:230 a69e-a69f:230 a6f0-a6f1:230 a806-a806:9 a82c-a82c:9 a8c4-a8c4:9 a8e0-a8f1:230 a92b-a92d:220 a953-a953:9 a9b3-a9b3:7 a9c0-a9c0:9 aab0-aab0:230 aab2-aab3:230 aab4-aab4:220 aab7-aab8:230 aabe-aabf:230 aac1-aac1:230 aaf6-aaf6:9 abed-abed:9 fb1e-fb1e:26 fe20-fe26:230 fe27-fe2d:220 fe2e-fe2f:230";

struct Tables {
    apart: HashMap<char, String>,
    together: HashMap<(char, char), char>,
    compat: HashMap<char, String>,
    classes: Vec<(u32, u32, u8)>,
}

fn tables() -> Tables {
    let mut t = Tables { apart: HashMap::new(), together: HashMap::new(), compat: HashMap::new(), classes: Vec::new() };
    let two: Vec<char> = TWO.chars().collect();
    for c in two.chunks(3) {
        t.apart.insert(c[0], c[1..].iter().collect());
        t.together.insert((c[1], c[2]), c[0]);
    }
    for c in ONE.chars().collect::<Vec<_>>().chunks(2) {
        t.apart.insert(c[0], c[1].to_string());
    }
    for c in ODD.chars().collect::<Vec<_>>().chunks(3) {
        t.apart.insert(c[0], c[1..].iter().collect());
    }
    let mut compat = COMPAT.chars();
    while let (Some(n), Some(c)) = (compat.next(), compat.next()) {
        let parts = compat.by_ref().take(n as usize - 96).collect();
        t.compat.insert(c, parts);
    }
    t.classes = CLASSES
        .split(' ')
        .filter_map(|run| {
            let (range, class) = run.split_once(':')?;
            let (first, last) = range.split_once('-')?;
            Some((u32::from_str_radix(first, 16).ok()?, u32::from_str_radix(last, 16).ok()?, class.parse().ok()?))
        })
        .collect();
    t
}

impl Tables {
    fn class(&self, c: char) -> u8 {
        let c = c as u32;
        let at = self.classes.partition_point(|(_, last, _)| *last < c);
        self.classes.get(at).filter(|(first, ..)| *first <= c).map_or(0, |x| x.2)
    }

    fn take_apart(&self, c: char, compat: bool, out: &mut Vec<char>) {
        let n = c as u32;
        // A Korean syllable: its two or three letters, worked out.
        if (0xAC00..0xD7A4).contains(&n) {
            let s = n - 0xAC00;
            out.extend([0x1100 + s / 588, 0x1161 + s % 588 / 28].into_iter().filter_map(char::from_u32));
            if s % 28 > 0 {
                out.extend(char::from_u32(0x11A7 + s % 28));
            }
            return;
        }
        // Full-width ASCII.
        if compat && (0xFF01..0xFF5F).contains(&n) {
            out.extend(char::from_u32(n - 0xFEE0));
            return;
        }
        match self.apart.get(&c).or_else(|| if compat { self.compat.get(&c) } else { None }) {
            Some(parts) => parts.chars().for_each(|p| self.take_apart(p, compat, out)),
            None => out.push(c),
        }
    }

    fn joined(&self, a: char, b: char) -> Option<char> {
        let (x, y) = (a as u32, b as u32);
        if (0x1100..0x1113).contains(&x) && (0x1161..0x1176).contains(&y) {
            return char::from_u32(0xAC00 + ((x - 0x1100) * 21 + y - 0x1161) * 28);
        }
        if (0xAC00..0xD7A4).contains(&x) && (x - 0xAC00) % 28 == 0 && (0x11A8..0x11C3).contains(&y) {
            return char::from_u32(x + y - 0x11A7);
        }
        self.together.get(&(a, b)).copied()
    }
}

/// The text in a form, or nothing for a name that isn't one.
pub fn normalize(text: &str, form: &str) -> Option<String> {
    let (compat, compose) = match form {
        "NFC" => (false, true),
        "NFD" => (false, false),
        "NFKC" => (true, true),
        "NFKD" => (true, false),
        _ => return None,
    };
    if text.is_ascii() {
        return Some(text.to_string());
    }
    thread_local!(static TABLES: Tables = tables());
    TABLES.with(|t| {
        let mut out: Vec<char> = Vec::with_capacity(text.len());
        text.chars().for_each(|c| t.take_apart(c, compat, &mut out));
        // Marks on one character go by their class.
        let mut i = 0;
        while i < out.len() {
            let n = out[i..].iter().take_while(|c| t.class(**c) > 0).count();
            out[i..i + n].sort_by_key(|c| t.class(*c));
            i += n.max(1);
        }
        if !compose {
            return Some(out.into_iter().collect());
        }
        let mut made: Vec<char> = Vec::with_capacity(out.len());
        let mut start: Option<usize> = None;
        let mut last = 0;
        for c in out {
            let class = t.class(c);
            if let Some(s) = start {
                // (Next to its base, or after marks of lower classes only.)
                if made.len() == s + 1 || (last != 0 && last < class) {
                    if let Some(one) = t.joined(made[s], c) {
                        made[s] = one;
                        continue;
                    }
                }
            }
            if class == 0 {
                start = Some(made.len());
            }
            last = class;
            made.push(c);
        }
        Some(made.into_iter().collect())
    })
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn forms() {
        let n = |t: &str, f: &str| normalize(t, f).unwrap();
        assert_eq!(n("Việt Nam", "NFD"), "Vie\u{323}\u{302}t Nam");
        // (The marks in the other order are the same text.)
        assert_eq!(n("Vie\u{302}\u{323}t Nam", "NFC"), "Việt Nam");
        assert_eq!(n("한국", "NFD").chars().count(), 6);
        assert_eq!(n(&n("한국", "NFD"), "NFC"), "한국");
        assert_eq!(n("ﬁ²Ａ", "NFKC"), "fi2A");
        assert_eq!(n("ﬁ²Ａ", "NFC"), "ﬁ²Ａ");
        assert_eq!(n("\u{212B}", "NFC"), "Å");
        assert!(normalize("a", "NFX").is_none());
    }
}
