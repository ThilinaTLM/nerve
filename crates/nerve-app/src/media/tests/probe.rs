use super::*;

#[test]
fn parses_a_rotated_phone_video() {
    let json = r#"{"streams":[
      {"codec_type":"video","codec_name":"h264","width":1920,"height":1080,
       "avg_frame_rate":"30000/1001","side_data_list":[{"rotation":-90}]},
      {"codec_type":"audio","codec_name":"aac"}],
     "format":{"duration":"12.5","format_name":"mov,mp4"}}"#;
    let info = parse(json).unwrap();
    let v = info.video.unwrap();
    assert_eq!((v.width, v.height, v.rotation), (1080, 1920, 270));
    assert!((v.fps - 29.97).abs() < 0.01);
    assert_eq!(info.audio.unwrap().codec, "aac");
    assert_eq!(info.duration, Some(12.5));
}

#[test]
fn cover_art_is_not_a_video() {
    let json = r#"{"streams":[
      {"codec_type":"video","codec_name":"mjpeg","width":500,"height":500,
       "disposition":{"attached_pic":1}},
      {"codec_type":"audio","codec_name":"opus"}],"format":{"duration":"3"}}"#;
    let info = parse(json).unwrap();
    assert!(info.video.is_none());
    assert_eq!(info.audio.unwrap().codec, "opus");
}
