#version 450
layout(location = 0) in flat uint i_value;
layout(location = 0) out uint o_color;
void main() { o_color = i_value; }
