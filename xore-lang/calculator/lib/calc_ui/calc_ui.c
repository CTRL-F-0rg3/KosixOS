#include <gtk/gtk.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>


typedef struct {
    GtkEntry *display;
    double acc;
    int pending_op; // -1 = brak, 0 = +, 1 = -, 2 = *, 3 = /
    bool has_acc;
    bool reset_next;
} CalcState;

static CalcState g_state = { .pending_op = -1 };

static void set_display_str(const char *s) {
    if (g_state.display) {
        gtk_editable_set_text(GTK_EDITABLE(g_state.display), s);
    }
}

static double get_display_num(void) {
    const char *txt = gtk_editable_get_text(GTK_EDITABLE(g_state.display));
    return txt ? strtod(txt, NULL) : 0.0;
}

static void on_digit_clicked(GtkButton *btn, gpointer user_data) {
    (void)user_data;
    const char *label = gtk_button_get_label(btn);
    if (g_state.reset_next) {
        set_display_str(label);
        g_state.reset_next = false;
        return;
    }
    const char *cur = gtk_editable_get_text(GTK_EDITABLE(g_state.display));
    if (strcmp(cur, "0") == 0 && strcmp(label, ".") != 0) {
        set_display_str(label);
        return;
    }
    char buf[128];
    snprintf(buf, sizeof(buf), "%s%s", cur, label);
    set_display_str(buf);
}

static double xore_calc_eval(int op, double a, double b, int *err_flag) {
    if (err_flag) *err_flag = 0;
    switch (op) {
        case 0: return a + b;
        case 1: return a - b;
        case 2: return a * b;
        case 3:
            if (b == 0.0) {
                if (err_flag) *err_flag = 1;
                return 0.0;
            }
            return a / b;
        default:
            if (err_flag) *err_flag = 1;
            return 0.0;
    }
}
static void on_clear_clicked(GtkButton *btn, gpointer user_data) {
    (void)btn;
    (void)user_data;
    g_state.acc = 0.0;
    g_state.pending_op = -1;
    g_state.has_acc = false;
    g_state.reset_next = false;
    set_display_str("0");
}

static void on_op_clicked(GtkButton *btn, gpointer user_data) {
    (void)user_data;
    const char *op = gtk_button_get_label(btn);
    g_state.acc = get_display_num();
    g_state.has_acc = true;
    g_state.reset_next = true;

    if (strcmp(op, "+") == 0) g_state.pending_op = 0;
    else if (strcmp(op, "-") == 0) g_state.pending_op = 1;
    else if (strcmp(op, "*") == 0) g_state.pending_op = 2;
    else if (strcmp(op, "/") == 0) g_state.pending_op = 3;
}

static void on_eq_clicked(GtkButton *btn, gpointer user_data) {
    (void)btn;
    (void)user_data;
    if (!g_state.has_acc || g_state.pending_op < 0) return;

    double rhs = get_display_num();
    int err = 0;
    double res = xore_calc_eval(g_state.pending_op, g_state.acc, rhs, &err);

    char buf[128];
    if (err != 0) {
        snprintf(buf, sizeof(buf), "ERR");
    } else {
        snprintf(buf, sizeof(buf), "%.10g", res);
    }
    set_display_str(buf);
    g_state.acc = res;
    g_state.pending_op = -1;
    g_state.reset_next = true;
}

static void on_activate(GtkApplication *app, gpointer user_data) {
    const char *title = (const char *)user_data;

    GtkWidget *win = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(win), title ? title : "xore calc");
    gtk_window_set_default_size(GTK_WINDOW(win), 280, 360);

    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    gtk_widget_set_margin_top(box, 10);
    gtk_widget_set_margin_bottom(box, 10);
    gtk_widget_set_margin_start(box, 10);
    gtk_widget_set_margin_end(box, 10);

    GtkWidget *entry = gtk_entry_new();
    gtk_editable_set_editable(GTK_EDITABLE(entry), FALSE);
    gtk_entry_set_alignment(GTK_ENTRY(entry), 1.0f);
    gtk_editable_set_text(GTK_EDITABLE(entry), "0");
    g_state.display = GTK_ENTRY(entry);
    gtk_box_append(GTK_BOX(box), entry);

    GtkWidget *grid = gtk_grid_new();
    gtk_grid_set_row_spacing(GTK_GRID(grid), 6);
    gtk_grid_set_column_spacing(GTK_GRID(grid), 6);
    gtk_box_append(GTK_BOX(box), grid);

    const char *rows[4][4] = {
        { "7", "8", "9", "/" },
        { "4", "5", "6", "*" },
        { "1", "2", "3", "-" },
        { "C", "0", "=", "+" },
    };

    for (int r = 0; r < 4; r++) {
        for (int c = 0; c < 4; c++) {
            const char *lbl = rows[r][c];
            GtkWidget *btn = gtk_button_new_with_label(lbl);
            gtk_widget_set_hexpand(btn, TRUE);
            gtk_widget_set_vexpand(btn, TRUE);

            if (strcmp(lbl, "C") == 0) {
                g_signal_connect(btn, "clicked", G_CALLBACK(on_clear_clicked), NULL);
            } else if (strcmp(lbl, "=") == 0) {
                g_signal_connect(btn, "clicked", G_CALLBACK(on_eq_clicked), NULL);
            } else if (lbl[0] == '+' || lbl[0] == '-' || lbl[0] == '*' || lbl[0] == '/') {
                g_signal_connect(btn, "clicked", G_CALLBACK(on_op_clicked), NULL);
            } else {
                g_signal_connect(btn, "clicked", G_CALLBACK(on_digit_clicked), NULL);
            }

            gtk_grid_attach(GTK_GRID(grid), btn, c, r, 1, 1);
        }
    }

    gtk_window_set_child(GTK_WINDOW(win), box);
    gtk_window_present(GTK_WINDOW(win));
}

int calc_ui_init(int argc, void *argv) {
    (void)argc;
    (void)argv;
    return 0;
}

void calc_ui_set_display(const char *text) {
    set_display_str(text);
}

int calc_ui_run(const char *title) {
    GtkApplication *app = gtk_application_new("org.xore.calc", G_APPLICATION_DEFAULT_FLAGS);
    g_signal_connect(app, "activate", G_CALLBACK(on_activate), (gpointer)title);
    int status = g_application_run(G_APPLICATION(app), 0, NULL);
    g_object_unref(app);
    return status;
}