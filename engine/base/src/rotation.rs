pub const ROT_Q:i32=16384;
pub fn rotation_coefficients(degrees:f64)->(i32,i32){
    if !degrees.is_finite(){return (ROT_Q,0)}
    let (s,c)=degrees.rem_euclid(360.0).to_radians().sin_cos();
    ((c*f64::from(ROT_Q)).round() as i32,(s*f64::from(ROT_Q)).round() as i32)
}
