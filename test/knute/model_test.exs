defmodule Knute.TUI.ModelTest do
  use ExUnit.Case
  alias Knute.TUI.Model

  test "clamp_cursor keeps cursor in bounds" do
    model = %Model{sessions: [%{}, %{}, %{}], view: :sessions, cursor: 5}
    assert Model.clamp_cursor(model).cursor == 2

    model = %Model{sessions: [%{}, %{}, %{}], view: :sessions, cursor: -1}
    assert Model.clamp_cursor(model).cursor == 0
  end

  test "clamp_cursor handles empty list" do
    model = %Model{sessions: [], view: :sessions, cursor: 0}
    assert Model.clamp_cursor(model).cursor == 0
  end

  test "selected_item returns correct item" do
    sessions = [%{name: "a"}, %{name: "b"}, %{name: "c"}]
    model = %Model{sessions: sessions, view: :sessions, cursor: 1}
    assert Model.selected_item(model) == %{name: "b"}
  end

  test "set_flash sets message and timer" do
    model = %Model{} |> Model.set_flash("hello")
    assert model.flash == {"hello", :info}
    assert model.flash_timer == 10
  end

  test "tick_flash decrements and clears" do
    model = %Model{flash: {"msg", :info}, flash_timer: 1}
    model = Model.tick_flash(model)
    assert model.flash_timer == 0

    model = Model.tick_flash(model)
    assert model.flash == nil
  end
end
